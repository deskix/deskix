use crate::config::write_private_file;
use deskix_lib::SecretItem;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_SECRETS_DIR: &str = "/run/deskix-secrets";

pub fn secrets_dir() -> PathBuf {
    match std::env::var("DESKIX_SECRETS_DIR") {
        Ok(val) if !val.trim().is_empty() => PathBuf::from(val.trim()),
        _ => PathBuf::from(DEFAULT_SECRETS_DIR),
    }
}

pub fn validate_secret_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 128 || name == "." || name == ".." {
        return Err(format!("invalid secret name '{name}'"));
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    {
        return Err(format!("invalid secret name '{name}'"));
    }
    Ok(())
}

fn is_tmpfs_path(path: &Path) -> bool {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return false;
    };

    // Match the longest mount point prefix against the target directory (or its parent).
    let candidate = if path.exists() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else if let Some(parent) = path.parent() {
        fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
    } else {
        path.to_path_buf()
    };

    let mut best_len = 0usize;
    let mut best_fstype = "";

    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(_device) = parts.next() else {
            continue;
        };
        let Some(mount_point) = parts.next() else {
            continue;
        };
        let Some(fstype) = parts.next() else {
            continue;
        };

        let mp = Path::new(mount_point);
        if candidate.starts_with(mp) && mount_point.len() >= best_len {
            best_len = mount_point.len();
            best_fstype = fstype;
        }
    }

    matches!(best_fstype, "tmpfs" | "ramfs")
}

/// Write decrypted secrets to RAM (`0700` dir, `0400` root-only files) and prune deleted ones.
/// Never logs secret values.
pub fn apply_secrets(dir: &Path, items: &[SecretItem], require_tmpfs: bool) -> Result<usize, String> {
    if let Ok(meta) = fs::symlink_metadata(dir)
        && meta.file_type().is_symlink()
    {
        return Err(format!("refusing symlink secrets directory {}", dir.display()));
    }

    if require_tmpfs && !is_tmpfs_path(dir) {
        return Err(format!(
            "refusing to write secrets to non-RAM path {}",
            dir.display()
        ));
    }

    // Validate every name before touching the filesystem.
    let mut expected_names = HashSet::with_capacity(items.len());
    for item in items {
        validate_secret_name(&item.name)?;
        expected_names.insert(item.name.as_str());
    }

    fs::create_dir_all(dir).map_err(|e| format!("create secrets dir {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("chmod secrets dir {}: {e}", dir.display()))?;
    }

    for item in items {
        let target = dir.join(&item.name);
        write_private_file(&target, item.value.as_bytes(), 0o400)?;
    }

    // Prune any secret file not present in the authoritative envelope.
    let entries = fs::read_dir(dir).map_err(|e| format!("read secrets dir: {e}"))?;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if !expected_names.contains(name_str)
            && let Ok(meta) = entry.file_type()
            && (meta.is_file() || meta.is_symlink())
        {
            let _ = fs::remove_file(entry.path());
        }
    }

    Ok(items.len())
}

pub fn clear_secrets(dir: &Path, require_tmpfs: bool) -> Result<usize, String> {
    if !dir.exists() {
        return Ok(0);
    }
    if let Ok(meta) = fs::symlink_metadata(dir)
        && meta.file_type().is_symlink()
    {
        return Err(format!("refusing symlink secrets directory {}", dir.display()));
    }
    if require_tmpfs && !is_tmpfs_path(dir) {
        return Err(format!(
            "refusing to clear secrets from non-RAM path {}",
            dir.display()
        ));
    }
    let mut removed = 0usize;
    let entries = fs::read_dir(dir).map_err(|e| format!("read secrets dir: {e}"))?;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.file_type()
            && (meta.is_file() || meta.is_symlink())
            && fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_secret_names() {
        assert!(validate_secret_name("wifi_psk").is_ok());
        assert!(validate_secret_name("db-pass.prod").is_ok());
        assert!(validate_secret_name("").is_err());
        assert!(validate_secret_name(".").is_err());
        assert!(validate_secret_name("..").is_err());
        assert!(validate_secret_name("../escape").is_err());
        assert!(validate_secret_name("a/b").is_err());
        assert!(validate_secret_name("has space").is_err());
    }

    #[test]
    fn applies_overwrites_and_prunes_secrets() {
        let dir = std::env::temp_dir().join(format!("deskix-secrets-test-{}", std::process::id()));
        let initial = vec![
            SecretItem {
                name: "wifi_psk".into(),
                value: "secret-1".into(),
            },
            SecretItem {
                name: "api_key".into(),
                value: "key-1".into(),
            },
        ];

        assert_eq!(apply_secrets(&dir, &initial, false).unwrap(), 2);
        assert_eq!(fs::read_to_string(dir.join("wifi_psk")).unwrap(), "secret-1");
        assert_eq!(fs::read_to_string(dir.join("api_key")).unwrap(), "key-1");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(dir.join("wifi_psk")).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o400);
        }

        // Update one secret and drop the other
        let updated = vec![SecretItem {
            name: "wifi_psk".into(),
            value: "secret-2".into(),
        }];
        assert_eq!(apply_secrets(&dir, &updated, false).unwrap(), 1);
        assert_eq!(fs::read_to_string(dir.join("wifi_psk")).unwrap(), "secret-2");
        assert!(!dir.join("api_key").exists());

        // Reject invalid name without mutating existing secrets
        let bad = vec![SecretItem {
            name: "../evil".into(),
            value: "nope".into(),
        }];
        assert!(apply_secrets(&dir, &bad, false).is_err());
        assert_eq!(fs::read_to_string(dir.join("wifi_psk")).unwrap(), "secret-2");

        assert_eq!(clear_secrets(&dir, false).unwrap(), 1);
        assert!(!dir.join("wifi_psk").exists());

        let _ = fs::remove_dir_all(&dir);
        assert_eq!(clear_secrets(&dir, false).unwrap(), 0);
    }
}
