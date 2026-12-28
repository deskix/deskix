use crate::config::{
    FirewallSnapshot, NodeConfig, PendingRollbackAlert, ProbationMode, ProbationState,
    clear_firewall_snapshot, clear_probation, load_firewall_snapshot, load_probation,
    read_boot_id, save_firewall_snapshot, save_pending_alert, save_probation, unix_now,
    write_private_file,
};
use crate::telemetry::read_active_generation;
use deskix_lib::{HealthStatus, crypto::verify_hex};
use std::{
    fs,
    future::Future,
    path::Path,
    process::{Child, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use tracing::{info, warn};

const NIX_B32: &[u8; 32] = b"0123456789abcdfghijklmnpqrsvwxyz";
pub const LIVE_PROBATION_SECS: i64 = 60;
pub const BOOT_GRACE_SECS: i64 = 120;
const SYSTEM_PROFILE: &str = "/nix/var/nix/profiles/system";

#[derive(Debug, Clone)]
pub struct DeployRequest {
    pub generation_id: String,
    pub store_path: String,
    pub signature: String,
    pub reboot_required: bool,
    pub cache_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeployOutcome {
    Promoted,
    RolledBack {
        failed_store_path: String,
        reverted_store_path: String,
        reason: String,
    },
    Rebooting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupRecovery {
    None,
    Promoted {
        generation_id: String,
        store_path: String,
    },
    RolledBack(PendingRollbackAlert),
    Rebooting,
}

pub struct InhibitorGuard {
    child: Option<Child>,
}

impl Drop for InhibitorGuard {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

pub fn validate_store_path(store_path: &str) -> Result<(), String> {
    let Some(rest) = store_path.strip_prefix("/nix/store/") else {
        return Err(format!("invalid store path (missing /nix/store/ prefix): {store_path}"));
    };
    if rest.is_empty()
        || rest.contains('/')
        || rest.contains("..")
        || rest.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(format!("invalid store path: {store_path}"));
    }
    let Some((hash, name)) = rest.split_once('-') else {
        return Err(format!("invalid store path (missing hash separator): {store_path}"));
    };
    if name.is_empty() || hash.len() != 32 || !hash.bytes().all(|b| NIX_B32.contains(&b)) {
        return Err(format!("invalid nix store hash in {store_path}"));
    }
    Ok(())
}

pub fn verify_closure_signature(
    signing_pub: &str,
    store_path: &str,
    signature: &str,
) -> Result<(), String> {
    if signing_pub.trim().is_empty() {
        return Err("missing pinned org signing_pub; refusing untrusted closure".into());
    }
    if signature.trim().is_empty() {
        return Err("missing closure signature; refusing unsigned build".into());
    }
    let payload = format!("deskix-closure:v1:{store_path}");
    verify_hex(signing_pub.trim(), payload.as_bytes(), signature.trim())
        .map_err(|e| format!("closure signature verification failed: {e}"))
}

pub fn resolve_cache_url(requested: &str, server_url: &str) -> String {
    let trimmed = requested.trim();
    if !trimmed.is_empty() {
        trimmed.trim_end_matches('/').to_string()
    } else {
        format!("{}/cache", server_url.trim_end_matches('/'))
    }
}

pub fn extract_host(url: &str) -> Result<String, String> {
    let rest = url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err(format!("missing host in URL: {url}"));
    }
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed
            .split_once(']')
            .map(|(h, _)| h)
            .ok_or_else(|| format!("invalid IPv6 host in URL: {url}"))?
    } else {
        host_port
            .split_once(':')
            .map(|(h, _)| h)
            .unwrap_or(host_port)
    };
    if host.is_empty() {
        return Err(format!("empty host in URL: {url}"));
    }
    Ok(host.to_string())
}

pub trait SystemOps: Sync {
    fn is_path_registered(&self, store_path: &str) -> impl Future<Output = bool> + Send;
    fn pull_closure(
        &self,
        store_path: &str,
        cache_url: &str,
        cache_pub: &str,
        cache_token: &str,
        data_dir: &Path,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn switch_test(
        &self,
        store_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn promote_boot(
        &self,
        store_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn prepare_oneshot_boot(
        &self,
        candidate_path: &str,
        previous_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn trigger_reboot(&self) -> impl Future<Output = Result<(), String>> + Send;
    fn probe_server_health(&self, server_url: &str) -> impl Future<Output = bool> + Send;
    fn snapshot_firewall(&self) -> impl Future<Output = FirewallSnapshot> + Send;
    fn reset_firewall_for_rollback(
        &self,
        snapshot: Option<&FirewallSnapshot>,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> impl Future<Output = ()> + Send;
    fn active_generation(&self) -> String;
    fn acquire_sleep_inhibitor(&self, secs: u64) -> InhibitorGuard;
}

pub struct RealSystemOps;

async fn capture_cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let fut = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(10), fut)
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

async fn pipe_stdin_cmd(program: &str, args: &[&str], input: &str) -> bool {
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(input.as_bytes()).await.is_err() {
            return false;
        }
        drop(stdin);
    }
    matches!(
        tokio::time::timeout(Duration::from_secs(10), child.wait()).await,
        Ok(Ok(status)) if status.success()
    )
}

async fn run_best_effort(program: &str, args: &[&str]) {
    let fut = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    let _ = tokio::time::timeout(Duration::from_secs(10), fut).await;
}

async fn run_command_streaming(
    cmd: &mut Command,
    log_fn: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("spawn command: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut out_lines = BufReader::new(stdout).lines();
    let mut err_lines = BufReader::new(stderr).lines();
    let mut out_done = false;
    let mut err_done = false;
    let mut last_err = String::new();
    let mut diag_err = String::new();

    while !out_done || !err_done {
        tokio::select! {
            line = out_lines.next_line(), if !out_done => {
                match line {
                    Ok(Some(l)) => log_fn("stdout", &l),
                    _ => out_done = true,
                }
            }
            line = err_lines.next_line(), if !err_done => {
                match line {
                    Ok(Some(l)) => {
                        let trimmed = l.trim();
                        if !trimmed.is_empty() {
                            if diag_err.is_empty()
                                && (trimmed.contains("failed") || trimmed.starts_with("error:"))
                            {
                                diag_err = trimmed.to_string();
                            }
                            last_err = trimmed.to_string();
                        }
                        log_fn("stderr", &l);
                    }
                    _ => err_done = true,
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("wait command: {e}"))?;
    if !status.success() {
        let code = status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".into());
        let detail = if !diag_err.is_empty() {
            &diag_err
        } else {
            &last_err
        };
        if detail.is_empty() {
            return Err(format!("command failed with exit status {code}"));
        }
        return Err(format!("command failed ({code}): {detail}"));
    }
    Ok(())
}

impl SystemOps for RealSystemOps {
    async fn is_path_registered(&self, store_path: &str) -> bool {
        Command::new("nix")
            .args(["--extra-experimental-features", "nix-command", "path-info", store_path])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .is_ok_and(|s| s.success())
    }

    async fn pull_closure(
        &self,
        store_path: &str,
        cache_url: &str,
        cache_pub: &str,
        cache_token: &str,
        data_dir: &Path,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> Result<(), String> {
        if cache_pub.trim().is_empty() {
            return Err("missing pinned cache_pub; refusing unsigned binary cache pull".into());
        }
        let host = extract_host(cache_url)?;
        let netrc_path = data_dir.join("cache.netrc");
        let netrc_body = format!("machine {host} login deskix password {cache_token}\n");
        write_private_file(&netrc_path, netrc_body.as_bytes(), 0o600)?;

        log_fn("stdout", &format!("pulling {store_path} from {cache_url}"));
        let mut cmd = Command::new("nix");
        cmd.args([
            "--extra-experimental-features",
            "nix-command",
            "copy",
            "--from",
            cache_url,
            "--option",
            "netrc-file",
            &netrc_path.to_string_lossy(),
            "--option",
            "trusted-public-keys",
            cache_pub.trim(),
            "--option",
            "require-sigs",
            "true",
            store_path,
        ]);
        let res = run_command_streaming(&mut cmd, log_fn).await;
        let _ = fs::remove_file(&netrc_path);
        res
    }

    async fn switch_test(
        &self,
        store_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> Result<(), String> {
        let bin = format!("{store_path}/bin/switch-to-configuration");
        log_fn("stdout", &format!("activating (test): {store_path}"));
        let mut cmd = Command::new(&bin);
        cmd.arg("test");
        run_command_streaming(&mut cmd, log_fn).await
    }

    async fn promote_boot(
        &self,
        store_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> Result<(), String> {
        log_fn("stdout", &format!("promoting generation to boot: {store_path}"));
        let mut set_cmd = Command::new("nix-env");
        set_cmd.args(["-p", SYSTEM_PROFILE, "--set", store_path]);
        run_command_streaming(&mut set_cmd, log_fn).await?;

        let bin = format!("{store_path}/bin/switch-to-configuration");
        let mut boot_cmd = Command::new(&bin);
        boot_cmd.arg("boot");
        run_command_streaming(&mut boot_cmd, log_fn).await
    }

    async fn prepare_oneshot_boot(
        &self,
        candidate_path: &str,
        _previous_path: &str,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) -> Result<(), String> {
        self.promote_boot(candidate_path, log_fn).await?;

        // Best-effort systemd-boot one-shot entry pinning when EFI bootctl is available.
        let bootctl_out = Command::new("bootctl")
            .args(["list", "--json=short"])
            .output()
            .await;
        if let Ok(out) = bootctl_out
            && out.status.success()
            && let Ok(entries) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            && entries.len() >= 2
        {
            let mut sorted_ids: Vec<(i64, String)> = entries
                .iter()
                .filter_map(|e| {
                    let id = e.get("id")?.as_str()?.to_string();
                    let gen_num = id
                        .split('-')
                        .filter_map(|p| p.parse::<i64>().ok())
                        .next_back()
                        .unwrap_or(0);
                    Some((gen_num, id))
                })
                .collect();
            sorted_ids.sort_by_key(|(g, _)| *g);
            if let (Some((_, cand_id)), Some((_, prev_id))) =
                (sorted_ids.last(), sorted_ids.get(sorted_ids.len() - 2))
            {
                let _ = Command::new("bootctl")
                    .args(["set-default", prev_id])
                    .status()
                    .await;
                let _ = Command::new("bootctl")
                    .args(["set-oneshot", cand_id])
                    .status()
                    .await;
                log_fn(
                    "stdout",
                    &format!("configured one-shot boot entry {cand_id} (default: {prev_id})"),
                );
            }
        }
        Ok(())
    }

    async fn trigger_reboot(&self) -> Result<(), String> {
        Command::new("systemctl")
            .arg("reboot")
            .status()
            .await
            .map_err(|e| format!("systemctl reboot: {e}"))?
            .success()
            .then_some(())
            .ok_or_else(|| "systemctl reboot failed".into())
    }

    async fn probe_server_health(&self, server_url: &str) -> bool {
        let Ok(client) = reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(5))
            .build()
        else {
            return false;
        };
        let url = format!("{}/api/health", server_url.trim_end_matches('/'));
        let Ok(resp) = client.get(&url).send().await else {
            return false;
        };
        if !resp.status().is_success() {
            return false;
        }
        resp.json::<HealthStatus>()
            .await
            .is_ok_and(|h| h.status == "ok")
    }

    async fn snapshot_firewall(&self) -> FirewallSnapshot {
        let iptables_v4 = capture_cmd_stdout("iptables-save", &[])
            .await
            .filter(|s| !s.trim().is_empty());
        let iptables_v6 = capture_cmd_stdout("ip6tables-save", &[])
            .await
            .filter(|s| !s.trim().is_empty());
        let nft_active = tokio::time::timeout(
            Duration::from_secs(5),
            Command::new("systemctl")
                .args(["is-active", "--quiet", "nftables.service"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .status(),
        )
        .await
        .is_ok_and(|r| r.is_ok_and(|s| s.success()));
        let nft_ruleset = if nft_active || (iptables_v4.is_none() && iptables_v6.is_none()) {
            capture_cmd_stdout("nft", &["list", "ruleset"]).await
        } else {
            None
        };
        FirewallSnapshot {
            iptables_v4,
            iptables_v6,
            nft_ruleset,
        }
    }

    async fn reset_firewall_for_rollback(
        &self,
        snapshot: Option<&FirewallSnapshot>,
        log_fn: &(dyn Fn(&str, &str) + Send + Sync),
    ) {
        // Stop candidate firewall units first so ExecStop / extraStopCommands actually execute
        // (NixOS X-ReloadIfChanged=true otherwise skips candidate firewall-stop on rollback).
        run_best_effort("systemctl", &["stop", "firewall.service"]).await;
        run_best_effort("systemctl", &["stop", "nftables.service"]).await;

        if let Some(snap) = snapshot {
            if let Some(ref rules) = snap.nft_ruleset {
                run_best_effort("nft", &["flush", "ruleset"]).await;
                if !rules.trim().is_empty() {
                    let _ = pipe_stdin_cmd("nft", &["-f", "-"], rules).await;
                }
                log_fn("stdout", "restored pre-switch nftables snapshot");
                return;
            }
            if snap.iptables_v4.is_some() || snap.iptables_v6.is_some() {
                if let Some(ref v4) = snap.iptables_v4 {
                    let _ = pipe_stdin_cmd("iptables-restore", &[], v4).await;
                }
                if let Some(ref v6) = snap.iptables_v6 {
                    let _ = pipe_stdin_cmd("ip6tables-restore", &[], v6).await;
                }
                log_fn("stdout", "restored pre-switch iptables snapshot");
                return;
            }
        }

        run_best_effort("iptables", &["-P", "OUTPUT", "ACCEPT"]).await;
        run_best_effort("iptables", &["-F", "OUTPUT"]).await;
        run_best_effort("ip6tables", &["-P", "OUTPUT", "ACCEPT"]).await;
        run_best_effort("ip6tables", &["-F", "OUTPUT"]).await;
    }

    fn active_generation(&self) -> String {
        read_active_generation()
    }

    fn acquire_sleep_inhibitor(&self, secs: u64) -> InhibitorGuard {
        let child = std::process::Command::new("systemd-inhibit")
            .args([
                "--what=sleep:shutdown",
                "--who=deskix-node",
                "--why=Deskix deployment probation",
                "--mode=block",
                "sleep",
                &secs.to_string(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        InhibitorGuard { child }
    }
}

pub async fn execute_deploy(
    data_dir: &Path,
    cfg: &NodeConfig,
    req: &DeployRequest,
    log_fn: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<DeployOutcome, String> {
    execute_deploy_with_ops(
        &RealSystemOps,
        data_dir,
        cfg,
        req,
        LIVE_PROBATION_SECS,
        BOOT_GRACE_SECS,
        Duration::from_secs(2),
        Duration::from_secs(3),
        log_fn,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn execute_deploy_with_ops<O: SystemOps>(
    ops: &O,
    data_dir: &Path,
    cfg: &NodeConfig,
    req: &DeployRequest,
    live_probation_secs: i64,
    boot_grace_secs: i64,
    settle_delay: Duration,
    poll_interval: Duration,
    log_fn: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<DeployOutcome, String> {
    // 1. Validate store path and verify org Ed25519 signature BEFORE any pull or switch.
    validate_store_path(&req.store_path)?;
    verify_closure_signature(&cfg.signing_pub, &req.store_path, &req.signature)?;

    // 2. Skip if already running this exact generation.
    let current = ops.active_generation();
    if current == req.store_path {
        log_fn("stdout", "already running target generation");
        return Ok(DeployOutcome::Promoted);
    }

    // 3. Pull closure from authenticated binary cache if not already registered locally.
    if !ops.is_path_registered(&req.store_path).await {
        let effective_cache_url = resolve_cache_url(&req.cache_url, &cfg.server_url);
        ops.pull_closure(
            &req.store_path,
            &effective_cache_url,
            &cfg.cache_pub,
            &cfg.cache_token,
            data_dir,
            log_fn,
        )
        .await?;
    } else {
        log_fn("stdout", "target closure already present in local nix store");
    }

    validate_store_path(&current).map_err(|_| {
        format!("cannot safely record rollback target from current generation '{current}'")
    })?;

    if req.reboot_required {
        let now = unix_now();
        let prob = ProbationState {
            generation_id: req.generation_id.clone(),
            candidate_store_path: req.store_path.clone(),
            previous_store_path: current.clone(),
            mode: ProbationMode::BootGrace,
            started_at: now,
            deadline_at: now + boot_grace_secs,
            boot_id: read_boot_id(),
        };
        save_probation(data_dir, &prob)?;
        if let Err(e) = ops
            .prepare_oneshot_boot(&req.store_path, &current, log_fn)
            .await
        {
            clear_probation(data_dir);
            return Err(format!("prepare one-shot boot failed: {e}"));
        }
        if let Err(e) = ops.trigger_reboot().await {
            clear_probation(data_dir);
            return Err(format!("reboot trigger failed: {e}"));
        }
        return Ok(DeployOutcome::Rebooting);
    }

    // 4. LiveTest with sleep inhibitor, firewall snapshot, persisted probation.json, and Dead-Man's-Switch.
    let _inhibitor = ops.acquire_sleep_inhibitor((live_probation_secs.max(1) + 30) as u64);
    let fw_snap = ops.snapshot_firewall().await;
    if fw_snap.iptables_v4.is_some()
        || fw_snap.iptables_v6.is_some()
        || fw_snap.nft_ruleset.is_some()
    {
        let _ = save_firewall_snapshot(data_dir, &fw_snap);
    }
    let now = unix_now();
    let prob = ProbationState {
        generation_id: req.generation_id.clone(),
        candidate_store_path: req.store_path.clone(),
        previous_store_path: current.clone(),
        mode: ProbationMode::LiveTest,
        started_at: now,
        deadline_at: now + live_probation_secs,
        boot_id: read_boot_id(),
    };
    save_probation(data_dir, &prob)?;

    if let Err(e) = ops.switch_test(&req.store_path, log_fn).await {
        let reason = format!("activation failed: {e}");
        return rollback_and_record(ops, data_dir, &prob, &reason, log_fn).await;
    }

    await_probation_or_rollback(
        ops,
        data_dir,
        &cfg.server_url,
        &prob,
        settle_delay,
        poll_interval,
        &format!("probation timeout ({live_probation_secs}s): server health check failed"),
        log_fn,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn await_probation_or_rollback<O: SystemOps>(
    ops: &O,
    data_dir: &Path,
    server_url: &str,
    prob: &ProbationState,
    settle_delay: Duration,
    poll_interval: Duration,
    timeout_reason: &str,
    log_fn: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<DeployOutcome, String> {
    if !settle_delay.is_zero() {
        tokio::time::sleep(settle_delay).await;
    }

    loop {
        if ops.probe_server_health(server_url).await {
            log_fn("stdout", "server health probe passed; promoting generation");
            if let Err(e) = ops.promote_boot(&prob.candidate_store_path, log_fn).await {
                let reason = format!("boot promotion failed: {e}");
                return rollback_and_record(ops, data_dir, prob, &reason, log_fn).await;
            }
            clear_firewall_snapshot(data_dir);
            clear_probation(data_dir);
            return Ok(DeployOutcome::Promoted);
        }

        if unix_now() >= prob.deadline_at {
            return rollback_and_record(ops, data_dir, prob, timeout_reason, log_fn).await;
        }

        let remaining = (prob.deadline_at - unix_now()).max(0) as u64;
        let wait = poll_interval.min(Duration::from_secs(remaining.max(1)));
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        } else {
            return rollback_and_record(ops, data_dir, prob, timeout_reason, log_fn).await;
        }
    }
}

async fn rollback_and_record<O: SystemOps>(
    ops: &O,
    data_dir: &Path,
    prob: &ProbationState,
    reason: &str,
    log_fn: &(dyn Fn(&str, &str) + Send + Sync),
) -> Result<DeployOutcome, String> {
    warn!(
        generation_id = %prob.generation_id,
        previous = %prob.previous_store_path,
        %reason,
        "rolling back generation"
    );
    log_fn(
        "stderr",
        &format!("rolling back to {}: {reason}", prob.previous_store_path),
    );

    let fw_snap = load_firewall_snapshot(data_dir);
    ops.reset_firewall_for_rollback(fw_snap.as_ref(), log_fn)
        .await;
    clear_firewall_snapshot(data_dir);

    if let Err(e) = ops.switch_test(&prob.previous_store_path, log_fn).await {
        log_fn("stderr", &format!("rollback switch error: {e}"));
    }

    let alert = PendingRollbackAlert {
        generation_id: prob.generation_id.clone(),
        failed_store_path: prob.candidate_store_path.clone(),
        reverted_store_path: prob.previous_store_path.clone(),
        reason: reason.to_string(),
    };
    let _ = save_pending_alert(data_dir, &alert);
    clear_probation(data_dir);

    Ok(DeployOutcome::RolledBack {
        failed_store_path: alert.failed_store_path,
        reverted_store_path: alert.reverted_store_path,
        reason: alert.reason,
    })
}

pub async fn recover_probation_on_startup(data_dir: &Path, cfg: &NodeConfig) -> StartupRecovery {
    recover_probation_on_startup_with_ops(
        &RealSystemOps,
        data_dir,
        cfg,
        Duration::from_secs(2),
        Duration::from_secs(3),
        BOOT_GRACE_SECS,
    )
    .await
}

async fn recover_probation_on_startup_with_ops<O: SystemOps>(
    ops: &O,
    data_dir: &Path,
    cfg: &NodeConfig,
    settle_delay: Duration,
    poll_interval: Duration,
    boot_grace_secs: i64,
) -> StartupRecovery {
    let Some(prob) = load_probation(data_dir) else {
        return StartupRecovery::None;
    };
    let log_fn = |stream: &str, line: &str| {
        if stream == "stderr" {
            warn!("[recover] {line}");
        } else {
            info!("[recover] {line}");
        }
    };

    match prob.mode {
        ProbationMode::LiveTest => {
            if unix_now() >= prob.deadline_at {
                let outcome = rollback_and_record(
                    ops,
                    data_dir,
                    &prob,
                    "probation expired while service was offline",
                    &log_fn,
                )
                .await;
                return match outcome {
                    Ok(DeployOutcome::RolledBack {
                        failed_store_path,
                        reverted_store_path,
                        reason,
                    }) => StartupRecovery::RolledBack(PendingRollbackAlert {
                        generation_id: prob.generation_id,
                        failed_store_path,
                        reverted_store_path,
                        reason,
                    }),
                    _ => StartupRecovery::None,
                };
            }
            let _inhibitor =
                ops.acquire_sleep_inhibitor(((prob.deadline_at - unix_now()).max(1) + 30) as u64);
            match await_probation_or_rollback(
                ops,
                data_dir,
                &cfg.server_url,
                &prob,
                settle_delay,
                poll_interval,
                "probation timeout after restart: server health check failed",
                &log_fn,
            )
            .await
            {
                Ok(DeployOutcome::Promoted) => StartupRecovery::Promoted {
                    generation_id: prob.generation_id,
                    store_path: prob.candidate_store_path,
                },
                Ok(DeployOutcome::RolledBack {
                    failed_store_path,
                    reverted_store_path,
                    reason,
                }) => StartupRecovery::RolledBack(PendingRollbackAlert {
                    generation_id: prob.generation_id,
                    failed_store_path,
                    reverted_store_path,
                    reason,
                }),
                _ => StartupRecovery::None,
            }
        }
        ProbationMode::BootGrace => {
            let current_boot = read_boot_id();
            if current_boot == prob.boot_id {
                let alert = PendingRollbackAlert {
                    generation_id: prob.generation_id.clone(),
                    failed_store_path: prob.candidate_store_path.clone(),
                    reverted_store_path: prob.previous_store_path.clone(),
                    reason: "reboot did not occur".into(),
                };
                let _ = save_pending_alert(data_dir, &alert);
                clear_firewall_snapshot(data_dir);
                clear_probation(data_dir);
                return StartupRecovery::RolledBack(alert);
            }
            if ops.active_generation() != prob.candidate_store_path {
                let alert = PendingRollbackAlert {
                    generation_id: prob.generation_id.clone(),
                    failed_store_path: prob.candidate_store_path.clone(),
                    reverted_store_path: ops.active_generation(),
                    reason: "system booted into previous generation instead of candidate".into(),
                };
                let _ = save_pending_alert(data_dir, &alert);
                clear_firewall_snapshot(data_dir);
                clear_probation(data_dir);
                return StartupRecovery::RolledBack(alert);
            }

            let mut grace_prob = prob.clone();
            grace_prob.deadline_at = unix_now() + boot_grace_secs;
            if !settle_delay.is_zero() {
                tokio::time::sleep(settle_delay).await;
            }
            loop {
                if ops.probe_server_health(&cfg.server_url).await {
                    if ops
                        .promote_boot(&grace_prob.candidate_store_path, &log_fn)
                        .await
                        .is_ok()
                    {
                        clear_firewall_snapshot(data_dir);
                        clear_probation(data_dir);
                        return StartupRecovery::Promoted {
                            generation_id: grace_prob.generation_id,
                            store_path: grace_prob.candidate_store_path,
                        };
                    }
                    break;
                }
                if unix_now() >= grace_prob.deadline_at {
                    break;
                }
                tokio::time::sleep(poll_interval).await;
            }
            let alert = PendingRollbackAlert {
                generation_id: grace_prob.generation_id,
                failed_store_path: grace_prob.candidate_store_path,
                reverted_store_path: grace_prob.previous_store_path,
                reason: format!("boot grace timeout ({boot_grace_secs}s): rebooting to default"),
            };
            let _ = save_pending_alert(data_dir, &alert);
            clear_firewall_snapshot(data_dir);
            clear_probation(data_dir);
            let _ = ops.trigger_reboot().await;
            StartupRecovery::Rebooting
        }
    }
}

pub async fn run_local_rollback() -> Result<(), String> {
    let current = read_active_generation();
    let entries = fs::read_dir("/nix/var/nix/profiles")
        .map_err(|e| format!("read system profiles: {e}"))?;

    let mut gens: Vec<(u64, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if let Some(rest) = name_str.strip_prefix("system-")
            && let Some(num_str) = rest.strip_suffix("-link")
            && let Ok(num) = num_str.parse::<u64>()
            && let Ok(target) = fs::read_link(entry.path())
        {
            gens.push((num, target.to_string_lossy().into_owned()));
        }
    }
    gens.sort_by_key(|(n, _)| *n);

    let prev = gens
        .iter()
        .rev()
        .find(|(_, target)| target != &current)
        .map(|(n, target)| (*n, target.clone()))
        .ok_or_else(|| "no previous NixOS generation found to roll back to".to_string())?;

    let (gen_num, prev_path) = prev;
    let log_fn = |stream: &str, line: &str| {
        if stream == "stderr" {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };
    let mut switch_cmd = Command::new(format!("{prev_path}/bin/switch-to-configuration"));
    switch_cmd.arg("switch");
    run_command_streaming(&mut switch_cmd, &log_fn).await?;

    let mut set_cmd = Command::new("nix-env");
    set_cmd.args(["-p", SYSTEM_PROFILE, "--set", &prev_path]);
    run_command_streaming(&mut set_cmd, &log_fn).await?;

    println!("Rolled back to generation {gen_num}: {prev_path}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use deskix_lib::crypto::{generate_keypair, sign_hex};
    use std::sync::{Arc, Mutex};

    struct MockOps {
        registered: bool,
        switch_fail_on: Option<String>,
        health_ok: bool,
        active: Arc<Mutex<String>>,
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl MockOps {
        fn new(active: &str) -> Self {
            Self {
                registered: false,
                switch_fail_on: None,
                health_ok: true,
                active: Arc::new(Mutex::new(active.to_string())),
                calls: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    impl SystemOps for MockOps {
        async fn is_path_registered(&self, _store_path: &str) -> bool {
            self.registered
        }

        async fn pull_closure(
            &self,
            store_path: &str,
            _cache_url: &str,
            _cache_pub: &str,
            _cache_token: &str,
            _data_dir: &Path,
            _log_fn: &(dyn Fn(&str, &str) + Send + Sync),
        ) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("pull:{store_path}"));
            Ok(())
        }

        async fn switch_test(
            &self,
            store_path: &str,
            _log_fn: &(dyn Fn(&str, &str) + Send + Sync),
        ) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("switch:{store_path}"));
            if self.switch_fail_on.as_deref() == Some(store_path) {
                return Err("boom".into());
            }
            *self.active.lock().unwrap() = store_path.to_string();
            Ok(())
        }

        async fn promote_boot(
            &self,
            store_path: &str,
            _log_fn: &(dyn Fn(&str, &str) + Send + Sync),
        ) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("promote:{store_path}"));
            Ok(())
        }

        async fn prepare_oneshot_boot(
            &self,
            candidate_path: &str,
            _previous_path: &str,
            _log_fn: &(dyn Fn(&str, &str) + Send + Sync),
        ) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("oneshot:{candidate_path}"));
            Ok(())
        }

        async fn trigger_reboot(&self) -> Result<(), String> {
            self.calls.lock().unwrap().push("reboot".into());
            Ok(())
        }

        async fn probe_server_health(&self, _server_url: &str) -> bool {
            self.calls.lock().unwrap().push("probe".into());
            self.health_ok
        }

        async fn snapshot_firewall(&self) -> FirewallSnapshot {
            self.calls.lock().unwrap().push("fw_snapshot".into());
            FirewallSnapshot {
                iptables_v4: Some("*filter\nCOMMIT\n".into()),
                ..Default::default()
            }
        }

        async fn reset_firewall_for_rollback(
            &self,
            _snapshot: Option<&FirewallSnapshot>,
            _log_fn: &(dyn Fn(&str, &str) + Send + Sync),
        ) {
            self.calls.lock().unwrap().push("fw_reset".into());
        }

        fn active_generation(&self) -> String {
            self.active.lock().unwrap().clone()
        }

        fn acquire_sleep_inhibitor(&self, _secs: u64) -> InhibitorGuard {
            InhibitorGuard { child: None }
        }
    }

    const OLD_PATH: &str = "/nix/store/11111111111111111111111111111111-old-nixos";
    const NEW_PATH: &str = "/nix/store/00000000000000000000000000000000-new-nixos";

    #[test]
    fn validates_store_paths() {
        assert!(validate_store_path(OLD_PATH).is_ok());
        assert!(validate_store_path("/etc/passwd").is_err());
        assert!(validate_store_path("/nix/store/../evil-x").is_err());
        assert!(validate_store_path("/nix/store/badhash-x").is_err());
        assert!(validate_store_path("/nix/store/11111111111111111111111111111111-a/b").is_err());
    }

    #[test]
    fn verifies_closure_signature() {
        let kp = generate_keypair().unwrap();
        let payload = format!("deskix-closure:v1:{NEW_PATH}");
        let sig = sign_hex(&kp.secret_key, payload.as_bytes()).unwrap();
        assert!(verify_closure_signature(&kp.public_key, NEW_PATH, &sig).is_ok());
        assert!(verify_closure_signature(&kp.public_key, OLD_PATH, &sig).is_err());
        assert!(verify_closure_signature("", NEW_PATH, &sig).is_err());
        assert!(verify_closure_signature(&kp.public_key, NEW_PATH, "").is_err());
    }

    #[test]
    fn resolves_cache_url_from_server_url_when_empty() {
        assert_eq!(
            resolve_cache_url("", "http://192.168.1.10:8080"),
            "http://192.168.1.10:8080/cache"
        );
        assert_eq!(
            resolve_cache_url("   ", "https://deskix.internal:8080///"),
            "https://deskix.internal:8080/cache"
        );
        assert_eq!(
            resolve_cache_url("https://cache.example.com/nix/", "https://deskix.internal:8080"),
            "https://cache.example.com/nix"
        );
    }

    #[test]
    fn extracts_cache_host() {
        assert_eq!(extract_host("http://10.0.2.2:8080/cache").unwrap(), "10.0.2.2");
        assert_eq!(extract_host("https://deskix.dev/cache").unwrap(), "deskix.dev");
        assert_eq!(extract_host("http://[::1]:8080/cache").unwrap(), "::1");
        assert!(extract_host("").is_err());
    }

    #[tokio::test]
    async fn live_deploy_promotes_on_health_ok() {
        let dir = std::env::temp_dir().join(format!("deskix-dep-ok-{}", std::process::id()));
        let kp = generate_keypair().unwrap();
        let sig = sign_hex(&kp.secret_key, format!("deskix-closure:v1:{NEW_PATH}").as_bytes()).unwrap();
        let cfg = NodeConfig {
            server_url: "http://127.0.0.1:8080".into(),
            node_id: "n1".into(),
            group_id: "default".into(),
            signing_pub: kp.public_key,
            cache_pub: "deskix-1:pub".into(),
            cache_token: "tok".into(),
        };
        let req = DeployRequest {
            generation_id: "g1".into(),
            store_path: NEW_PATH.into(),
            signature: sig,
            reboot_required: false,
            cache_url: "http://127.0.0.1:8080/cache".into(),
        };
        let ops = MockOps::new(OLD_PATH);
        let log_fn = |_: &str, _: &str| {};
        let out = execute_deploy_with_ops(
            &ops,
            &dir,
            &cfg,
            &req,
            5,
            10,
            Duration::ZERO,
            Duration::ZERO,
            &log_fn,
        )
        .await
        .unwrap();
        assert_eq!(out, DeployOutcome::Promoted);
        assert!(load_probation(&dir).is_none());
        assert!(load_firewall_snapshot(&dir).is_none());
        let calls = ops.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                format!("pull:{NEW_PATH}"),
                "fw_snapshot".to_string(),
                format!("switch:{NEW_PATH}"),
                "probe".to_string(),
                format!("promote:{NEW_PATH}"),
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn live_deploy_auto_reverts_on_probation_timeout() {
        let dir = std::env::temp_dir().join(format!("deskix-dep-to-{}", std::process::id()));
        let kp = generate_keypair().unwrap();
        let sig = sign_hex(&kp.secret_key, format!("deskix-closure:v1:{NEW_PATH}").as_bytes()).unwrap();
        let cfg = NodeConfig {
            server_url: "http://127.0.0.1:8080".into(),
            node_id: "n1".into(),
            group_id: "default".into(),
            signing_pub: kp.public_key,
            cache_pub: "deskix-1:pub".into(),
            cache_token: "tok".into(),
        };
        let req = DeployRequest {
            generation_id: "g2".into(),
            store_path: NEW_PATH.into(),
            signature: sig,
            reboot_required: false,
            cache_url: "http://127.0.0.1:8080/cache".into(),
        };
        let mut ops = MockOps::new(OLD_PATH);
        ops.health_ok = false;
        let log_fn = |_: &str, _: &str| {};
        let out = execute_deploy_with_ops(
            &ops,
            &dir,
            &cfg,
            &req,
            0,
            10,
            Duration::ZERO,
            Duration::ZERO,
            &log_fn,
        )
        .await
        .unwrap();
        assert!(matches!(out, DeployOutcome::RolledBack { .. }));
        assert!(load_probation(&dir).is_none());
        assert!(load_firewall_snapshot(&dir).is_none());
        assert_eq!(ops.active_generation(), OLD_PATH);
        let calls = ops.calls.lock().unwrap().clone();
        let reset_idx = calls.iter().position(|c| c == "fw_reset").expect("expected fw_reset");
        let revert_idx = calls
            .iter()
            .position(|c| c == &format!("switch:{OLD_PATH}"))
            .expect("expected rollback switch");
        assert!(reset_idx < revert_idx, "fw_reset must run before rollback switch");
        assert!(crate::config::load_pending_alert(&dir).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn live_deploy_reverts_when_switch_fails() {
        let dir = std::env::temp_dir().join(format!("deskix-dep-sw-{}", std::process::id()));
        let kp = generate_keypair().unwrap();
        let sig = sign_hex(&kp.secret_key, format!("deskix-closure:v1:{NEW_PATH}").as_bytes()).unwrap();
        let cfg = NodeConfig {
            server_url: "http://127.0.0.1:8080".into(),
            node_id: "n1".into(),
            group_id: "default".into(),
            signing_pub: kp.public_key,
            cache_pub: "deskix-1:pub".into(),
            cache_token: "tok".into(),
        };
        let req = DeployRequest {
            generation_id: "g3".into(),
            store_path: NEW_PATH.into(),
            signature: sig,
            reboot_required: false,
            cache_url: "http://127.0.0.1:8080/cache".into(),
        };
        let mut ops = MockOps::new(OLD_PATH);
        ops.switch_fail_on = Some(NEW_PATH.into());
        let log_fn = |_: &str, _: &str| {};
        let out = execute_deploy_with_ops(
            &ops,
            &dir,
            &cfg,
            &req,
            5,
            10,
            Duration::ZERO,
            Duration::ZERO,
            &log_fn,
        )
        .await
        .unwrap();
        assert!(matches!(out, DeployOutcome::RolledBack { .. }));
        assert!(load_probation(&dir).is_none());
        assert!(load_firewall_snapshot(&dir).is_none());
        let calls = ops.calls.lock().unwrap().clone();
        let reset_idx = calls.iter().position(|c| c == "fw_reset").expect("expected fw_reset");
        let revert_idx = calls
            .iter()
            .position(|c| c == &format!("switch:{OLD_PATH}"))
            .expect("expected rollback switch");
        assert!(reset_idx < revert_idx, "fw_reset must run before rollback switch");
        assert!(crate::config::load_pending_alert(&dir).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn startup_recovery_reverts_expired_probation() {
        let dir = std::env::temp_dir().join(format!("deskix-rec-{}", std::process::id()));
        let cfg = NodeConfig {
            server_url: "http://127.0.0.1:8080".into(),
            node_id: "n1".into(),
            group_id: "default".into(),
            signing_pub: String::new(),
            cache_pub: String::new(),
            cache_token: String::new(),
        };
        save_probation(
            &dir,
            &ProbationState {
                generation_id: "g4".into(),
                candidate_store_path: NEW_PATH.into(),
                previous_store_path: OLD_PATH.into(),
                mode: ProbationMode::LiveTest,
                started_at: 1,
                deadline_at: 2,
                boot_id: "b1".into(),
            },
        )
        .unwrap();
        let ops = MockOps::new(NEW_PATH);
        let rec = recover_probation_on_startup_with_ops(
            &ops,
            &dir,
            &cfg,
            Duration::ZERO,
            Duration::ZERO,
            1,
        )
        .await;
        assert!(matches!(rec, StartupRecovery::RolledBack(_)));
        assert_eq!(ops.active_generation(), OLD_PATH);
        assert!(load_probation(&dir).is_none());
        assert!(crate::config::load_pending_alert(&dir).is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
