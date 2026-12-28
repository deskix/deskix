use deskix_lib::crypto::{KeyPairHex, generate_keypair};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeConfig {
    pub server_url: String,
    pub node_id: String,
    pub group_id: String,
    #[serde(default)]
    pub signing_pub: String,
    #[serde(default)]
    pub cache_pub: String,
    #[serde(default)]
    pub cache_token: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProbationMode {
    LiveTest,
    BootGrace,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProbationState {
    pub generation_id: String,
    pub candidate_store_path: String,
    pub previous_store_path: String,
    pub mode: ProbationMode,
    pub started_at: i64,
    pub deadline_at: i64,
    #[serde(default)]
    pub boot_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FirewallSnapshot {
    #[serde(default)]
    pub iptables_v4: Option<String>,
    #[serde(default)]
    pub iptables_v6: Option<String>,
    #[serde(default)]
    pub nft_ruleset: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingRollbackAlert {
    pub generation_id: String,
    pub failed_store_path: String,
    pub reverted_store_path: String,
    pub reason: String,
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn read_boot_id() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Write a file atomically with strict Unix permissions (never world-readable even briefly).
pub fn write_private_file(path: &Path, contents: &[u8], mode: u32) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("missing parent dir for {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid file path {}", path.display()))?;
    let tmp_path = parent.join(format!(".tmp-{file_name}-{}", std::process::id()));

    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }

    let mut file = opts
        .open(&tmp_path)
        .map_err(|e| format!("open temp file {}: {e}", tmp_path.display()))?;
    file.write_all(contents)
        .map_err(|e| format!("write temp file {}: {e}", tmp_path.display()))?;
    file.sync_all()
        .map_err(|e| format!("sync temp file {}: {e}", tmp_path.display()))?;
    drop(file);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(mode))
            .map_err(|e| format!("chmod {}: {e}", tmp_path.display()))?;
    }

    fs::rename(&tmp_path, path)
        .map_err(|e| format!("rename {} -> {}: {e}", tmp_path.display(), path.display()))?;
    Ok(())
}

pub fn load_or_create_keypair(data_dir: &Path) -> Result<KeyPairHex, String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {e}"))?;
    let key_path = data_dir.join("node.key");

    if key_path.exists() {
        let raw = fs::read_to_string(&key_path).map_err(|e| format!("read key: {e}"))?;
        return serde_json::from_str(&raw).map_err(|e| format!("parse key: {e}"));
    }

    let kp = generate_keypair().map_err(|e| format!("keygen: {e}"))?;
    let json = serde_json::to_string_pretty(&kp).map_err(|e| e.to_string())?;
    write_private_file(&key_path, json.as_bytes(), 0o600)?;
    Ok(kp)
}

pub fn save_node_config(data_dir: &Path, cfg: &NodeConfig) -> Result<(), String> {
    let cfg_path = data_dir.join("node.json");
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    write_private_file(&cfg_path, json.as_bytes(), 0o600)
}

pub fn load_node_config(data_dir: &Path) -> Result<NodeConfig, String> {
    let cfg_path = data_dir.join("node.json");
    let raw = fs::read_to_string(&cfg_path).map_err(|e| {
        format!(
            "failed to read {}: {e} (did you run `deskix bind` first?)",
            cfg_path.display()
        )
    })?;
    serde_json::from_str(&raw).map_err(|e| format!("parse config: {e}"))
}

pub fn save_probation(data_dir: &Path, state: &ProbationState) -> Result<(), String> {
    let path = data_dir.join("probation.json");
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    write_private_file(&path, json.as_bytes(), 0o600)
}

pub fn load_probation(data_dir: &Path) -> Option<ProbationState> {
    let raw = fs::read_to_string(data_dir.join("probation.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_probation(data_dir: &Path) {
    let _ = fs::remove_file(data_dir.join("probation.json"));
}

pub fn save_pending_alert(data_dir: &Path, alert: &PendingRollbackAlert) -> Result<(), String> {
    let path = data_dir.join("pending_alert.json");
    let json = serde_json::to_string_pretty(alert).map_err(|e| e.to_string())?;
    write_private_file(&path, json.as_bytes(), 0o600)
}

pub fn load_pending_alert(data_dir: &Path) -> Option<PendingRollbackAlert> {
    let raw = fs::read_to_string(data_dir.join("pending_alert.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_pending_alert(data_dir: &Path) {
    let _ = fs::remove_file(data_dir.join("pending_alert.json"));
}

pub fn save_firewall_snapshot(data_dir: &Path, snap: &FirewallSnapshot) -> Result<(), String> {
    let path = data_dir.join("firewall-snapshot.json");
    let json = serde_json::to_string(snap).map_err(|e| e.to_string())?;
    write_private_file(&path, json.as_bytes(), 0o600)
}

pub fn load_firewall_snapshot(data_dir: &Path) -> Option<FirewallSnapshot> {
    let raw = fs::read_to_string(data_dir.join("firewall-snapshot.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_firewall_snapshot(data_dir: &Path) {
    let _ = fs::remove_file(data_dir.join("firewall-snapshot.json"));
}

pub fn clear_node_binding(data_dir: &Path) {
    for name in [
        "node.json",
        "probation.json",
        "pending_alert.json",
        "firewall-snapshot.json",
    ] {
        let _ = fs::remove_file(data_dir.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_config_backwards_compatible_and_private() {
        let dir = std::env::temp_dir().join(format!("deskix-cfg-test-{}", unix_now()));
        let old_json = r#"{"server_url":"http://127.0.0.1:8080","node_id":"n1","group_id":"default"}"#;
        let parsed: NodeConfig = serde_json::from_str(old_json).unwrap();
        assert_eq!(parsed.signing_pub, "");
        assert_eq!(parsed.cache_pub, "");
        assert_eq!(parsed.cache_token, "");

        save_node_config(&dir, &parsed).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("node.json")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn probation_and_alert_roundtrip() {
        let dir = std::env::temp_dir().join(format!("deskix-prob-test-{}", std::process::id()));
        let prob = ProbationState {
            generation_id: "g1".into(),
            candidate_store_path: "/nix/store/00000000000000000000000000000000-new".into(),
            previous_store_path: "/nix/store/11111111111111111111111111111111-old".into(),
            mode: ProbationMode::LiveTest,
            started_at: 100,
            deadline_at: 160,
            boot_id: "boot-1".into(),
        };
        save_probation(&dir, &prob).unwrap();
        assert_eq!(load_probation(&dir), Some(prob));
        clear_probation(&dir);
        assert_eq!(load_probation(&dir), None);

        let alert = PendingRollbackAlert {
            generation_id: "g1".into(),
            failed_store_path: "/nix/store/00000000000000000000000000000000-new".into(),
            reverted_store_path: "/nix/store/11111111111111111111111111111111-old".into(),
            reason: "timeout".into(),
        };
        save_pending_alert(&dir, &alert).unwrap();
        assert_eq!(load_pending_alert(&dir), Some(alert));
        clear_pending_alert(&dir);
        assert_eq!(load_pending_alert(&dir), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_node_binding_removes_state_keeps_key() {
        let dir = std::env::temp_dir().join(format!("deskix-unbind-test-{}", std::process::id()));
        let _ = load_or_create_keypair(&dir).unwrap();
        save_node_config(
            &dir,
            &NodeConfig {
                server_url: "http://127.0.0.1:8080".into(),
                node_id: "n1".into(),
                group_id: "default".into(),
                signing_pub: String::new(),
                cache_pub: String::new(),
                cache_token: String::new(),
            },
        )
        .unwrap();
        save_pending_alert(
            &dir,
            &PendingRollbackAlert {
                generation_id: "g1".into(),
                failed_store_path: "a".into(),
                reverted_store_path: "b".into(),
                reason: "r".into(),
            },
        )
        .unwrap();
        clear_node_binding(&dir);
        assert!(dir.join("node.key").exists());
        assert!(!dir.join("node.json").exists());
        assert!(!dir.join("pending_alert.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
