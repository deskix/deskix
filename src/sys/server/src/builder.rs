use crate::cache::index_closure;
use crate::state::{AppState, unix_now};
use deskix_lib::{
    EvalDiffView, FirewallPolicy, LogChunk, NetworkPolicy, Policy, ServerMessage, SshPolicy,
    StabilityPolicy,
};
use serde::Deserialize;
use sqlx::Row;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tracing::{error, info};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StagedTarget {
    pub workspace_dir: PathBuf,
    pub policy_json: String,
    pub custom_nix: String,
    pub hardware_nix: String,
    pub channel: String,
}

pub fn is_placeholder_or_empty_hardware(hw: &str) -> bool {
    let trimmed = hw.trim();
    if trimmed.is_empty() {
        return true;
    }
    trimmed.contains("fileSystems.\"/\"") && trimmed.contains("/dev/null")
}

pub fn validate_channel(channel: &str) -> Result<String, String> {
    let trimmed = channel.trim();
    match trimmed {
        "stable" | "nixos-26.05" => Ok("nixos-26.05".into()),
        "unstable" | "nixos-unstable" => Ok("nixos-unstable".into()),
        other => {
            if other.is_empty()
                || other.len() > 64
                || other.contains("..")
                || !other.as_bytes()[0].is_ascii_alphanumeric()
                || !other
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
            {
                return Err(format!("invalid nix channel '{other}'"));
            }
            Ok(other.to_string())
        }
    }
}

pub fn validate_group_channel(channel: &str) -> Result<String, String> {
    if channel.trim().is_empty() {
        return Ok(String::new());
    }
    validate_channel(channel)
}

pub fn resolve_effective_channel(org_channel: &str, group_channel: &str) -> Result<String, String> {
    if group_channel.trim().is_empty() {
        validate_channel(org_channel)
    } else {
        validate_channel(group_channel)
    }
}

async fn load_org_baseline(db: &sqlx::SqlitePool) -> Result<(Policy, String, String), String> {
    let row = sqlx::query(
        "SELECT policy_json, custom_nix, channel FROM org_settings WHERE id = 'default'",
    )
    .fetch_optional(db)
    .await
    .map_err(|e| format!("db: {e}"))?;

    if let Some(row) = row {
        let p_str: String = row.get("policy_json");
        let policy: Policy = serde_json::from_str(&p_str).unwrap_or_default();
        let custom_nix: String = row.get("custom_nix");
        let channel: String = row.get("channel");
        let resolved_channel = if channel.trim().is_empty() {
            "nixos-26.05".into()
        } else {
            channel
        };
        Ok((policy, custom_nix, resolved_channel))
    } else {
        Ok((Policy::default(), String::new(), "nixos-26.05".into()))
    }
}

#[derive(Debug, Clone, Default)]
pub struct DraftOverride {
    pub policy: Option<Policy>,
    pub custom_nix: Option<String>,
    pub hardware_nix: Option<String>,
    pub channel: Option<String>,
}

pub(crate) fn resolve_flake_ref(repo_dir: &Path) -> Result<String, String> {
    if let Ok(explicit) = std::env::var("DESKIX_FLAKE_REF") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    let repo_abs = fs::canonicalize(repo_dir)
        .map_err(|e| format!("canonicalize repo dir: {e}"))?;
    if repo_abs.join(".git").exists() {
        Ok(format!("git+file://{}", repo_abs.display()))
    } else {
        Ok(format!("path:{}", repo_abs.display()))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEvalOutput {
    hostname: String,
    apps: Vec<String>,
    tcp_ports: Vec<u16>,
    udp_ports: Vec<u16>,
    ssh_enabled: bool,
    gc_options: String,
    configuration_limit: u32,
}

fn push_unique<T: PartialEq>(dst: &mut Vec<T>, items: Vec<T>) {
    for item in items {
        if !dst.contains(&item) {
            dst.push(item);
        }
    }
}

pub fn merge_policy(base: &Policy, overlay: &Policy) -> Policy {
    let mut apps = base.apps.clone();
    push_unique(&mut apps, overlay.apps.clone());

    let mut flatpaks = base.flatpaks.clone();
    push_unique(&mut flatpaks, overlay.flatpaks.clone());

    let network = match (&base.network, &overlay.network) {
        (None, None) => None,
        (Some(n), None) | (None, Some(n)) => Some(n.clone()),
        (Some(b), Some(o)) => {
            let fw = match (&b.firewall, &o.firewall) {
                (None, None) => None,
                (Some(f), None) | (None, Some(f)) => Some(f.clone()),
                (Some(bf), Some(of)) => {
                    let mut tcp = bf.allowed_tcp_ports.clone();
                    push_unique(&mut tcp, of.allowed_tcp_ports.clone());
                    let mut udp = bf.allowed_udp_ports.clone();
                    push_unique(&mut udp, of.allowed_udp_ports.clone());
                    Some(FirewallPolicy {
                        enable: of.enable.or(bf.enable),
                        allowed_tcp_ports: tcp,
                        allowed_udp_ports: udp,
                    })
                }
            };
            Some(NetworkPolicy { firewall: fw })
        }
    };

    let ssh = match (&base.ssh, &overlay.ssh) {
        (None, None) => None,
        (Some(s), None) | (None, Some(s)) => Some(s.clone()),
        (Some(b), Some(o)) => Some(SshPolicy {
            enable: o.enable.or(b.enable),
            password_authentication: o.password_authentication.or(b.password_authentication),
        }),
    };

    let stability = match (&base.stability, &overlay.stability) {
        (None, None) => None,
        (Some(s), None) | (None, Some(s)) => Some(s.clone()),
        (Some(b), Some(o)) => Some(StabilityPolicy {
            gc_older_than: o.gc_older_than.clone().or_else(|| b.gc_older_than.clone()),
            configuration_limit: o.configuration_limit.or(b.configuration_limit),
        }),
    };

    Policy {
        hostname: overlay.hostname.clone().or_else(|| base.hostname.clone()),
        apps,
        flatpaks,
        network,
        ssh,
        stability,
        gpu: overlay.gpu.clone().or_else(|| base.gpu.clone()),
    }
}

pub fn translate_nix_error(raw: &str) -> String {
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if let Some(msg) = trimmed.strip_prefix("error: Deskix:") {
            return format!("Deskix:{msg}");
        }
    }
    if raw.contains("has conflicting definition values") {
        return "config conflict between policy and custom.nix (use lib.mkForce or adjust policy)"
            .into();
    }
    if raw.contains("infinite recursion encountered") {
        return "infinite recursion in nix config (check custom.nix imports/overrides)".into();
    }
    if raw.contains("syntax error") {
        return "nix syntax error in custom.nix or hardware.nix".into();
    }
    if raw.contains("hash mismatch in fixed-output derivation") {
        return "source hash mismatch in derivation".into();
    }
    if raw.contains("cannot open connection to remote store")
        || raw.contains("unable to download")
    {
        return "network or binary cache fetch failed".into();
    }
    if let Some(idx) = raw.find("attribute '") {
        let snippet = raw[idx..].lines().next().unwrap_or("");
        if snippet.contains("missing") {
            return format!("missing nixpkgs attribute or option: {snippet}");
        }
    }
    raw.lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("error:"))
        .unwrap_or("nix evaluation or build failed")
        .to_string()
}

pub async fn load_and_stage(
    state: &AppState,
    target_type: &str,
    target_id: &str,
    job_slug: &str,
) -> Result<StagedTarget, String> {
    load_and_stage_with_override(state, target_type, target_id, job_slug, None).await
}

pub async fn load_and_stage_with_override(
    state: &AppState,
    target_type: &str,
    target_id: &str,
    job_slug: &str,
    draft: Option<&DraftOverride>,
) -> Result<StagedTarget, String> {
    let (org_policy, org_custom_nix, org_channel) = load_org_baseline(&state.db).await?;

    let (policy, org_custom, group_custom_nix, node_custom_nix, hardware_nix, channel) =
        match target_type {
            "org" => {
                if target_id != "default" {
                    return Err(format!("org target not found: {target_id}"));
                }
                let mut policy = org_policy;
                let mut custom_nix = org_custom_nix;
                let mut raw_channel = org_channel;
                if let Some(ov) = draft {
                    if let Some(ref p) = ov.policy {
                        policy = p.clone();
                    }
                    if let Some(ref c) = ov.custom_nix {
                        custom_nix = c.clone();
                    }
                    if let Some(ref ch) = ov.channel {
                        raw_channel = ch.clone();
                    }
                }
                let channel = validate_channel(&raw_channel)?;
                (
                    policy,
                    custom_nix,
                    String::new(),
                    String::new(),
                    String::new(),
                    channel,
                )
            }
            "group" => {
                let row = sqlx::query(
                    "SELECT policy_json, custom_nix, channel FROM groups WHERE id = ?",
                )
                .bind(target_id)
                .fetch_optional(&state.db)
                .await
                .map_err(|e| format!("db: {e}"))?
                .ok_or_else(|| format!("group not found: {target_id}"))?;

                let p_str: String = row.get("policy_json");
                let mut group_policy: Policy = serde_json::from_str(&p_str).unwrap_or_default();
                let mut custom_nix: String = row.get("custom_nix");
                let mut group_channel: String = row.get("channel");
                let mut hardware_nix = String::new();
                if let Some(ov) = draft {
                    if let Some(ref p) = ov.policy {
                        group_policy = p.clone();
                    }
                    if let Some(ref c) = ov.custom_nix {
                        custom_nix = c.clone();
                    }
                    if let Some(ref hw) = ov.hardware_nix {
                        hardware_nix = hw.clone();
                    }
                    if let Some(ref ch) = ov.channel {
                        group_channel = ch.clone();
                    }
                }
                if draft.and_then(|ov| ov.hardware_nix.as_ref()).is_none() {
                    let hw_rows = sqlx::query("SELECT hardware_nix FROM nodes WHERE group_id = ?")
                        .bind(target_id)
                        .fetch_all(&state.db)
                        .await
                        .map_err(|e| format!("db: {e}"))?;
                    let mut unique_hw: Vec<String> = Vec::new();
                    for hw_row in hw_rows {
                        let h: String = hw_row.get("hardware_nix");
                        let t = h.trim();
                        if !is_placeholder_or_empty_hardware(t)
                            && !unique_hw.iter().any(|u| u.trim() == t)
                        {
                            unique_hw.push(h);
                        }
                    }
                    if unique_hw.len() == 1 {
                        hardware_nix = unique_hw.remove(0);
                    }
                }
                let merged = merge_policy(&org_policy, &group_policy);
                let channel = resolve_effective_channel(&org_channel, &group_channel)?;
                (
                    merged,
                    org_custom_nix,
                    custom_nix,
                    String::new(),
                    hardware_nix,
                    channel,
                )
            }
            "node" => {
                let node_row = sqlx::query(
                    "SELECT hostname, group_id, policy_json, custom_nix, hardware_nix FROM nodes WHERE id = ?",
                )
                .bind(target_id)
                .fetch_optional(&state.db)
                .await
                .map_err(|e| format!("db: {e}"))?
                .ok_or_else(|| format!("node not found: {target_id}"))?;

                let group_id: String = node_row.get("group_id");
                let group_row = sqlx::query(
                    "SELECT policy_json, custom_nix, channel FROM groups WHERE id = ?",
                )
                .bind(&group_id)
                .fetch_optional(&state.db)
                .await
                .map_err(|e| format!("db: {e}"))?
                .ok_or_else(|| format!("group not found: {group_id}"))?;

                let g_str: String = group_row.get("policy_json");
                let n_str: String = node_row.get("policy_json");
                let g_policy: Policy = serde_json::from_str(&g_str).unwrap_or_default();
                let mut n_policy: Policy = serde_json::from_str(&n_str).unwrap_or_default();
                let g_custom: String = group_row.get("custom_nix");
                let mut n_custom: String = node_row.get("custom_nix");
                let mut hardware_nix: String = node_row.get("hardware_nix");
                let group_channel: String = group_row.get("channel");
                let mut override_channel: Option<String> = None;

                if let Some(ov) = draft {
                    if let Some(ref p) = ov.policy {
                        n_policy = p.clone();
                    }
                    if let Some(ref c) = ov.custom_nix {
                        n_custom = c.clone();
                    }
                    if let Some(ref hw) = ov.hardware_nix {
                        hardware_nix = hw.clone();
                    }
                    if let Some(ref ch) = ov.channel
                        && !ch.trim().is_empty()
                    {
                        override_channel = Some(ch.clone());
                    }
                }

                let org_and_group = merge_policy(&org_policy, &g_policy);
                let mut merged = merge_policy(&org_and_group, &n_policy);
                if merged.hostname.is_none() {
                    merged.hostname = Some(node_row.get("hostname"));
                }

                let channel = match override_channel {
                    Some(ref ch) => validate_channel(ch)?,
                    None => resolve_effective_channel(&org_channel, &group_channel)?,
                };

                (
                    merged,
                    org_custom_nix,
                    g_custom,
                    n_custom,
                    hardware_nix,
                    channel,
                )
            }
            _ => return Err("target_type must be 'org', 'group', or 'node'".into()),
        };

    let policy_json = serde_json::to_string_pretty(&policy).map_err(|e| e.to_string())?;
    let safe_slug: String = job_slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let workspace_dir = state.data_dir.join("workspaces").join(safe_slug);
    stage_workspace(
        &workspace_dir,
        &state.repo_dir,
        &policy_json,
        &org_custom,
        &group_custom_nix,
        &node_custom_nix,
        &hardware_nix,
    )?;

    let sections: Vec<(&str, &str)> = [
        ("# org custom.nix", org_custom.as_str()),
        ("# group custom.nix", group_custom_nix.as_str()),
        ("# node custom.nix", node_custom_nix.as_str()),
    ]
    .into_iter()
    .filter(|(_, content)| !content.trim().is_empty())
    .collect();

    let custom_nix_snapshot = match sections.as_slice() {
        [] => String::new(),
        [(_, single)] => (*single).to_string(),
        many => many
            .iter()
            .map(|(header, content)| format!("{header}\n{content}"))
            .collect::<Vec<_>>()
            .join("\n\n"),
    };

    Ok(StagedTarget {
        workspace_dir,
        policy_json,
        custom_nix: custom_nix_snapshot,
        hardware_nix,
        channel,
    })
}

fn stage_workspace(
    workspace_dir: &Path,
    repo_dir: &Path,
    policy_json: &str,
    org_custom_nix: &str,
    group_custom_nix: &str,
    node_custom_nix: &str,
    hardware_nix: &str,
) -> Result<(), String> {
    fs::create_dir_all(workspace_dir).map_err(|e| format!("create workspace: {e}"))?;

    let module_src = repo_dir.join("src/nix/module.nix");
    fs::copy(&module_src, workspace_dir.join("module.nix"))
        .map_err(|e| format!("copy module.nix from {}: {e}", module_src.display()))?;

    fs::write(workspace_dir.join("deskix-policy.json"), policy_json)
        .map_err(|e| format!("write deskix-policy.json: {e}"))?;

    let org_custom_content = if org_custom_nix.trim().is_empty() {
        "{ ... }: {}\n"
    } else {
        org_custom_nix
    };
    fs::write(workspace_dir.join("org-custom.nix"), org_custom_content)
        .map_err(|e| format!("write org-custom.nix: {e}"))?;

    let group_custom_content = if group_custom_nix.trim().is_empty() {
        "{ ... }: {}\n"
    } else {
        group_custom_nix
    };
    fs::write(workspace_dir.join("group-custom.nix"), group_custom_content)
        .map_err(|e| format!("write group-custom.nix: {e}"))?;

    let custom_content = if node_custom_nix.trim().is_empty() {
        "{ ... }: {}\n"
    } else {
        node_custom_nix
    };
    fs::write(workspace_dir.join("custom.nix"), custom_content)
        .map_err(|e| format!("write custom.nix: {e}"))?;

    let hw_content = if hardware_nix.trim().is_empty() {
        // Placeholder profile so eval and test builds run before real hardware data is saved.
        "{ ... }: {\n  fileSystems.\"/\" = { device = \"/dev/null\"; fsType = \"ext4\"; };\n  boot.loader.systemd-boot.enable = true;\n}\n"
    } else {
        hardware_nix
    };
    fs::write(workspace_dir.join("hardware.nix"), hw_content)
        .map_err(|e| format!("write hardware.nix: {e}"))?;

    let default_nix = r#"{
  flakeRef,
  channel ? "nixos-26.05",
  system ? "x86_64-linux",
}:
let
  deskix = builtins.getFlake flakeRef;
  nixpkgs =
    if channel == "nixos-26.05" || channel == "stable" then
      deskix.inputs.nixpkgs
    else
      builtins.getFlake ("github:NixOS/nixpkgs/" + channel);
  deskixNode = deskix.packages.${system}.deskix-node;
  sys = nixpkgs.lib.nixosSystem {
    inherit system;
    modules = [
      ./module.nix
      ./hardware.nix
      ./org-custom.nix
      ./group-custom.nix
      ./custom.nix
      {
        system.stateVersion = nixpkgs.lib.mkDefault "26.05";
        services.deskix.node = {
          enable = true;
          package = deskixNode;
          policyFile = ./deskix-policy.json;
        };
      }
    ];
  };
in
sys // {
  toplevel = sys.config.system.build.toplevel;
  evalSummary = {
    hostname = sys.config.networking.hostName;
    apps = map (p: p.pname or p.name or "unknown") sys.config.environment.systemPackages;
    tcpPorts = sys.config.networking.firewall.allowedTCPPorts;
    udpPorts = sys.config.networking.firewall.allowedUDPPorts;
    sshEnabled = sys.config.services.openssh.enable;
    gcOptions = sys.config.nix.gc.options;
    configurationLimit = sys.config.boot.loader.systemd-boot.configurationLimit;
  };
}
"#;
    fs::write(workspace_dir.join("default.nix"), default_nix)
        .map_err(|e| format!("write default.nix: {e}"))?;

    Ok(())
}

pub async fn eval_target(
    state: &AppState,
    target_type: &str,
    target_id: &str,
    draft: Option<&DraftOverride>,
) -> Result<EvalDiffView, String> {
    let job_slug = format!("eval-{}", Uuid::new_v4());
    let staged = load_and_stage_with_override(state, target_type, target_id, &job_slug, draft).await?;
    let flake_ref = resolve_flake_ref(&state.repo_dir)?;
    let default_nix = staged.workspace_dir.join("default.nix");

    let out = Command::new("nix")
        .args([
            "eval",
            "--impure",
            "--json",
            "-f",
            &default_nix.to_string_lossy(),
            "evalSummary",
            "--argstr",
            "flakeRef",
            &flake_ref,
            "--argstr",
            "channel",
            &staged.channel,
        ])
        .output()
        .await;
    let _ = fs::remove_dir_all(&staged.workspace_dir);
    let out = out.map_err(|e| format!("run nix eval: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Ok(EvalDiffView {
            target_type: target_type.to_string(),
            target_id: target_id.to_string(),
            errors: vec![translate_nix_error(&stderr)],
            ..Default::default()
        });
    }

    let raw: RawEvalOutput =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("parse eval json: {e}"))?;

    let mut warnings = Vec::new();
    match target_type {
        "node" if is_placeholder_or_empty_hardware(&staged.hardware_nix) => {
            warnings.push(
                "Node hardware.nix is missing or placeholder; deploy blocked until hardware profile is set"
                    .to_string(),
            );
        }
        "group" => {
            let rows = sqlx::query("SELECT hostname, hardware_nix FROM nodes WHERE group_id = ?")
                .bind(target_id)
                .fetch_all(&state.db)
                .await
                .map_err(|e| format!("db: {e}"))?;
            let mut missing_hosts: Vec<String> = Vec::new();
            let mut distinct_hw: Vec<String> = Vec::new();
            for row in rows {
                let host: String = row.get("hostname");
                let hw: String = row.get("hardware_nix");
                if is_placeholder_or_empty_hardware(&hw) {
                    missing_hosts.push(host);
                } else {
                    let t = hw.trim();
                    if !distinct_hw.iter().any(|existing| existing == t) {
                        distinct_hw.push(t.to_string());
                    }
                }
            }
            if !missing_hosts.is_empty() {
                warnings.push(format!(
                    "Missing or placeholder hardware.nix on: {}; deploy blocked",
                    missing_hosts.join(", ")
                ));
            }
            if distinct_hw.len() > 1 {
                warnings.push(
                    "Group has heterogeneous hardware profiles; deploy per-node".to_string(),
                );
            }
        }
        _ => {}
    }

    Ok(EvalDiffView {
        target_type: target_type.to_string(),
        target_id: target_id.to_string(),
        hostname: raw.hostname,
        apps: raw.apps,
        tcp_ports: raw.tcp_ports,
        udp_ports: raw.udp_ports,
        ssh_enabled: raw.ssh_enabled,
        gc_options: raw.gc_options,
        configuration_limit: raw.configuration_limit,
        errors: Vec::new(),
        warnings,
    })
}

pub fn spawn_build(
    state: AppState,
    generation_id: String,
    target_type: String,
    target_id: String,
    staged: StagedTarget,
    deploy: bool,
    canary_node_ids: Option<Vec<String>>,
) {
    tokio::spawn(async move {
        let res = run_build_job(
            &state,
            &generation_id,
            &target_type,
            &target_id,
            &staged,
            deploy,
            canary_node_ids.as_deref(),
        )
        .await;
        if let Err((err_msg, full_log)) = res {
            error!(%generation_id, %err_msg, "build failed");
            let _ = sqlx::query(
                "UPDATE generations
                 SET status = 'failed', error_message = ?, build_log = ?, finished_at = ?
                 WHERE id = ?",
            )
            .bind(&err_msg)
            .bind(&full_log)
            .bind(unix_now())
            .bind(&generation_id)
            .execute(&state.db)
            .await;
            state
                .record_audit("system", "generation.build_failed", &generation_id, &err_msg)
                .await;
        }
    });
}

async fn run_build_job(
    state: &AppState,
    generation_id: &str,
    target_type: &str,
    target_id: &str,
    staged: &StagedTarget,
    deploy: bool,
    canary_node_ids: Option<&[String]>,
) -> Result<(), (String, String)> {
    let flake_ref = resolve_flake_ref(&state.repo_dir).map_err(|e| (e, String::new()))?;
    let default_nix = staged.workspace_dir.join("default.nix");

    let mut child = Command::new("nix")
        .args([
            "build",
            "--impure",
            "--no-link",
            "--print-out-paths",
            "-f",
            &default_nix.to_string_lossy(),
            "toplevel",
            "--argstr",
            "flakeRef",
            &flake_ref,
            "--argstr",
            "channel",
            &staged.channel,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| (format!("spawn nix build: {e}"), String::new()))?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut out_lines = BufReader::new(stdout).lines();
    let mut err_lines = BufReader::new(stderr).lines();

    let mut log_buf = String::new();
    let mut last_stdout = String::new();

    let mut out_done = false;
    let mut err_done = false;
    while !out_done || !err_done {
        tokio::select! {
            line = out_lines.next_line(), if !out_done => {
                match line {
                    Ok(Some(l)) => {
                        if !l.trim().is_empty() {
                            last_stdout = l.trim().to_string();
                        }
                        let _ = state.log_tx.send(LogChunk {
                            job_id: generation_id.to_string(),
                            stream: "stdout".into(),
                            line: l.clone(),
                        });
                        log_buf.push_str(&l);
                        log_buf.push('\n');
                    }
                    _ => out_done = true,
                }
            }
            line = err_lines.next_line(), if !err_done => {
                match line {
                    Ok(Some(l)) => {
                        let _ = state.log_tx.send(LogChunk {
                            job_id: generation_id.to_string(),
                            stream: "stderr".into(),
                            line: l.clone(),
                        });
                        log_buf.push_str(&l);
                        log_buf.push('\n');
                    }
                    _ => err_done = true,
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| (format!("wait nix build: {e}"), log_buf.clone()))?;

    if !status.success() || !last_stdout.starts_with("/nix/store/") {
        let readable = translate_nix_error(&log_buf);
        return Err((readable, log_buf));
    }

    let store_path = last_stdout;

    // Nix binary cache .narinfo responses are signed dynamically in pure Rust by cache.rs.
    let closure_sig = state
        .keys
        .sign_closure(&store_path)
        .map_err(|e| (e, log_buf.clone()))?;

    if let Err(e) = index_closure(state, &store_path).await {
        return Err((e, log_buf));
    }

    let _ = sqlx::query(
        "UPDATE generations
         SET status = 'ready', store_path = ?, closure_signature = ?, build_log = ?, finished_at = ?
         WHERE id = ?",
    )
    .bind(&store_path)
    .bind(&closure_sig)
    .bind(&log_buf)
    .bind(unix_now())
    .bind(generation_id)
    .execute(&state.db)
    .await;

    info!(%generation_id, %store_path, "build ready and signed");
    state
        .record_audit("system", "generation.built", generation_id, &store_path)
        .await;

    if deploy {
        dispatch_deploy(
            state,
            generation_id,
            target_type,
            target_id,
            &store_path,
            &closure_sig,
            canary_node_ids,
        )
        .await;
    }

    Ok(())
}

pub(crate) fn configured_cache_url() -> String {
    std::env::var("DESKIX_CACHE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub async fn dispatch_deploy(
    state: &AppState,
    generation_id: &str,
    target_type: &str,
    target_id: &str,
    store_path: &str,
    signature: &str,
    only_node_ids: Option<&[String]>,
) -> usize {
    let cache_url = configured_cache_url();

    let node_ids: Vec<String> = match target_type {
        "node" => {
            let _ = sqlx::query("UPDATE nodes SET desired_store_path = ? WHERE id = ?")
                .bind(store_path)
                .bind(target_id)
                .execute(&state.db)
                .await;
            vec![target_id.to_string()]
        }
        "group" => {
            if let Some(ids) = only_node_ids
                && !ids.is_empty()
            {
                for nid in ids {
                    let _ = sqlx::query(
                        "UPDATE nodes SET desired_store_path = ? WHERE id = ? AND group_id = ?",
                    )
                    .bind(store_path)
                    .bind(nid)
                    .bind(target_id)
                    .execute(&state.db)
                    .await;
                }
                ids.to_vec()
            } else {
                let _ = sqlx::query("UPDATE nodes SET desired_store_path = ? WHERE group_id = ?")
                    .bind(store_path)
                    .bind(target_id)
                    .execute(&state.db)
                    .await;
                sqlx::query("SELECT id FROM nodes WHERE group_id = ?")
                    .bind(target_id)
                    .fetch_all(&state.db)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| r.get("id"))
                    .collect()
            }
        }
        _ => Vec::new(),
    };

    let mut notified = 0usize;
    let live = state.live_nodes.read().await;
    for node_id in node_ids {
        if let Some(tx) = live.get(&node_id)
            && tx
                .send(ServerMessage::DeployCommand {
                    generation_id: generation_id.to_string(),
                    store_path: store_path.to_string(),
                    signature: signature.to_string(),
                    reboot_required: false,
                    cache_url: cache_url.clone(),
                })
                .await
                .is_ok()
        {
            notified += 1;
        }
    }
    notified
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_group_and_node_policy() {
        let group = Policy {
            hostname: Some("group-default".into()),
            apps: vec!["curl".into(), "jq".into()],
            network: Some(NetworkPolicy {
                firewall: Some(FirewallPolicy {
                    enable: Some(true),
                    allowed_tcp_ports: vec![8080],
                    allowed_udp_ports: vec![],
                }),
            }),
            ..Default::default()
        };
        let node = Policy {
            hostname: Some("laptop-1".into()),
            apps: vec!["jq".into(), "htop".into()],
            network: Some(NetworkPolicy {
                firewall: Some(FirewallPolicy {
                    enable: None,
                    allowed_tcp_ports: vec![22, 8080],
                    allowed_udp_ports: vec![51820],
                }),
            }),
            ..Default::default()
        };
        let merged = merge_policy(&group, &node);
        assert_eq!(merged.hostname.as_deref(), Some("laptop-1"));
        assert_eq!(merged.apps, vec!["curl", "jq", "htop"]);
        let fw = merged.network.unwrap().firewall.unwrap();
        assert_eq!(fw.enable, Some(true));
        assert_eq!(fw.allowed_tcp_ports, vec![8080, 22]);
        assert_eq!(fw.allowed_udp_ports, vec![51820]);
    }

    #[test]
    fn translates_common_nix_errors() {
        assert_eq!(
            translate_nix_error("trace...\nerror: Deskix: unknown nixpkgs package 'foo'"),
            "Deskix: unknown nixpkgs package 'foo'"
        );
        assert!(
            translate_nix_error("has conflicting definition values")
                .contains("config conflict")
        );
        assert!(translate_nix_error("infinite recursion encountered").contains("recursion"));
    }

    #[test]
    fn validates_channels_and_aliases() {
        assert_eq!(validate_channel("stable").unwrap(), "nixos-26.05");
        assert_eq!(validate_channel("nixos-26.05").unwrap(), "nixos-26.05");
        assert_eq!(validate_channel("unstable").unwrap(), "nixos-unstable");
        assert_eq!(validate_channel("nixos-unstable").unwrap(), "nixos-unstable");
        assert_eq!(validate_channel("nixos-25.11").unwrap(), "nixos-25.11");
        assert!(validate_channel("").is_err());
        assert!(validate_channel("../evil").is_err());
        assert!(validate_channel("nixos;rm -rf /").is_err());
        assert!(validate_channel("-bad").is_err());
    }

    #[test]
    fn resolves_git_repo_as_git_plus_file() {
        let dir = std::env::temp_dir().join(format!("deskix-repo-test-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join(".git")).unwrap();
        let ref_str = resolve_flake_ref(&dir).unwrap();
        assert!(ref_str.starts_with("git+file://"), "got {ref_str}");

        let plain = std::env::temp_dir().join(format!("deskix-plain-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&plain).unwrap();
        let plain_ref = resolve_flake_ref(&plain).unwrap();
        assert!(plain_ref.starts_with("path:"), "got {plain_ref}");

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&plain);
    }

    #[tokio::test]
    async fn draft_override_stages_without_mutating_db() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, status, created_at)
             VALUES ('n1', 'laptop-1', 'default', 'pk1', 'offline', 1)",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query("UPDATE groups SET policy_json = '{\"apps\":[\"curl\"]}' WHERE id = 'default'")
            .execute(&db)
            .await
            .unwrap();

        let data_dir = std::env::temp_dir().join(format!("deskix-draft-test-{}", Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let repo_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let state = AppState::new(db, keys, data_dir.clone(), repo_dir, None);

        let draft = DraftOverride {
            policy: Some(Policy {
                apps: vec!["jq".into()],
                ..Default::default()
            }),
            custom_nix: Some("{ ... }: { networking.domain = \"draft.local\"; }".into()),
            hardware_nix: None,
            channel: None,
        };
        let staged = load_and_stage_with_override(&state, "node", "n1", "eval-draft", Some(&draft))
            .await
            .unwrap();
        let merged: Policy = serde_json::from_str(&staged.policy_json).unwrap();
        assert_eq!(merged.apps, vec!["curl", "jq"]);
        assert_eq!(merged.hostname.as_deref(), Some("laptop-1"));
        assert!(staged.custom_nix.contains("draft.local"));

        // Confirm DB row remained untouched.
        let row = sqlx::query("SELECT policy_json, custom_nix FROM nodes WHERE id = 'n1'")
            .fetch_one(&state.db)
            .await
            .unwrap();
        let db_policy: String = row.get("policy_json");
        let db_custom: String = row.get("custom_nix");
        assert_eq!(db_policy, "{}");
        assert_eq!(db_custom, "");

        let _ = fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn detects_placeholder_and_empty_hardware() {
        assert!(is_placeholder_or_empty_hardware(""));
        assert!(is_placeholder_or_empty_hardware("   \n\t "));
        assert!(is_placeholder_or_empty_hardware(
            "{ ... }: { fileSystems.\"/\" = { device = \"/dev/null\"; fsType = \"ext4\"; }; }"
        ));
        assert!(!is_placeholder_or_empty_hardware(
            "{ modulesPath, ... }: { imports = [ (modulesPath + \"/virtualisation/qemu-vm.nix\") ]; }"
        ));
        assert!(!is_placeholder_or_empty_hardware(
            "{ ... }: { fileSystems.\"/\" = { device = \"/dev/nvme0n1p2\"; fsType = \"ext4\"; }; }"
        ));
    }

    #[tokio::test]
    async fn group_staging_uses_single_shared_hardware_profile() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let hw = "{ modulesPath, ... }: { imports = [ (modulesPath + \"/virtualisation/qemu-vm.nix\") ]; boot.loader.grub.enable = false; }\n";
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, hardware_nix, status, created_at)
             VALUES ('n1', 'vm-1', 'default', 'pk1', ?, 'offline', 1)",
        )
        .bind(hw)
        .execute(&db)
        .await
        .unwrap();

        let data_dir = std::env::temp_dir().join(format!("deskix-group-hw-test-{}", Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let repo_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let state = AppState::new(db, keys, data_dir.clone(), repo_dir, None);

        let staged = load_and_stage(&state, "group", "default", "eval-grp-hw")
            .await
            .unwrap();
        assert!(staged.hardware_nix.contains("qemu-vm.nix"));
        let _ = fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn validates_group_channel_inherit_and_commit_pin() {
        assert_eq!(validate_group_channel("").unwrap(), "");
        assert_eq!(validate_group_channel("   ").unwrap(), "");
        assert_eq!(validate_group_channel("stable").unwrap(), "nixos-26.05");
        let rev = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(validate_group_channel(rev).unwrap(), rev);
        assert!(validate_group_channel("../bad").is_err());
        assert_eq!(resolve_effective_channel(rev, "").unwrap(), rev);
        assert_eq!(
            resolve_effective_channel(rev, "nixos-unstable").unwrap(),
            "nixos-unstable"
        );
    }

    #[tokio::test]
    async fn stages_org_group_node_inheritance_and_channel_fallback() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();

        let rev = "abcdef0123456789abcdef0123456789abcdef01";
        sqlx::query(
            "UPDATE org_settings
             SET policy_json = '{\"apps\":[\"curl\"],\"ssh\":{\"passwordAuthentication\":false}}',
                 custom_nix = '{ ... }: { time.timeZone = \"UTC\"; }',
                 channel = ?
             WHERE id = 'default'",
        )
        .bind(rev)
        .execute(&db)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO groups (id, name, policy_json, custom_nix, channel, created_at)
             VALUES ('eng', 'Eng', '{\"apps\":[\"git\"]}', '{ ... }: { programs.git.enable = true; }', '', 1),
                    ('edge', 'Edge', '{\"apps\":[\"jq\"]}', '', 'nixos-unstable', 2)",
        )
        .execute(&db)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, policy_json, custom_nix, status, created_at)
             VALUES ('n1', 'dev-1', 'eng', 'pk1', '{\"apps\":[\"btop\"]}', '{ ... }: { networking.domain = \"local\"; }', 'offline', 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        let data_dir =
            std::env::temp_dir().join(format!("deskix-org-stage-test-{}", Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let repo_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let state = AppState::new(db, keys, data_dir.clone(), repo_dir, None);

        let staged = load_and_stage(&state, "node", "n1", "eval-org-3way")
            .await
            .unwrap();
        let merged: Policy = serde_json::from_str(&staged.policy_json).unwrap();
        assert_eq!(merged.apps, vec!["curl", "git", "btop"]);
        assert_eq!(merged.ssh.unwrap().password_authentication, Some(false));
        assert_eq!(staged.channel, rev);
        assert!(staged.custom_nix.contains("# org custom.nix"));
        assert!(staged.custom_nix.contains("# group custom.nix"));
        assert!(staged.custom_nix.contains("# node custom.nix"));

        let org_nix = fs::read_to_string(staged.workspace_dir.join("org-custom.nix")).unwrap();
        assert!(org_nix.contains("timeZone"));
        let default_nix = fs::read_to_string(staged.workspace_dir.join("default.nix")).unwrap();
        assert!(default_nix.contains("./org-custom.nix"));

        let edge_staged = load_and_stage(&state, "group", "edge", "eval-edge")
            .await
            .unwrap();
        assert_eq!(edge_staged.channel, "nixos-unstable");
        let edge_policy: Policy = serde_json::from_str(&edge_staged.policy_json).unwrap();
        assert_eq!(edge_policy.apps, vec!["curl", "jq"]);

        let _ = fs::remove_dir_all(&data_dir);
    }
}
