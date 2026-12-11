use deskix_lib::crypto::{KeyPairHex, generate_keypair};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeConfig {
    pub server_url: String,
    pub node_id: String,
    pub group_id: String,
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
    fs::write(&key_path, json).map_err(|e| format!("write key: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        let _ = fs::set_permissions(&key_path, perms);
    }

    Ok(kp)
}

pub fn save_node_config(data_dir: &Path, cfg: &NodeConfig) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {e}"))?;
    let cfg_path = data_dir.join("node.json");
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&cfg_path, json).map_err(|e| format!("write config: {e}"))
}

pub fn load_node_config(data_dir: &Path) -> Result<NodeConfig, String> {
    let cfg_path = data_dir.join("node.json");
    let raw = fs::read_to_string(&cfg_path)
        .map_err(|e| format!("failed to read {}: {e} (did you run `dnode bind` first?)", cfg_path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse config: {e}"))
}
