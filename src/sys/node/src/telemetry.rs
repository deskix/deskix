use deskix_lib::{HardwareSummary, NodeTelemetry};
use std::fs;
use std::path::Path;
use sysinfo::{Disks, System};

pub const MAX_HARDWARE_NIX_BYTES: usize = 128 * 1024;

pub const QEMU_VM_HARDWARE_NIX: &str = r#"{ modulesPath, ... }: {
  imports = [ (modulesPath + "/virtualisation/qemu-vm.nix") ];
  boot.loader.grub.enable = false;
  virtualisation = {
    memorySize = 1536;
    cores = 2;
    graphics = false;
    diskSize = 8192;
    writableStore = true;
    writableStoreUseTmpfs = false;
  };
  services.getty.autologinUser = "root";
  users.users.root.password = "";
}
"#;

pub fn capture_hardware_nix() -> Option<String> {
    capture_hardware_nix_from(
        Path::new("/etc/deskix/hardware.nix"),
        Path::new("/etc/nixos/hardware-configuration.nix"),
        Path::new("/proc/mounts"),
    )
}

pub fn capture_hardware_nix_from(
    deskix_hw_path: &Path,
    nixos_hw_path: &Path,
    proc_mounts_path: &Path,
) -> Option<String> {
    for candidate in [deskix_hw_path, nixos_hw_path] {
        if let Ok(content) = fs::read_to_string(candidate)
            && !content.trim().is_empty()
            && content.len() <= MAX_HARDWARE_NIX_BYTES
        {
            return Some(content);
        }
    }

    if let Ok(mounts) = fs::read_to_string(proc_mounts_path) {
        for line in mounts.lines() {
            let mut cols = line.split_whitespace();
            let _dev = cols.next();
            let mountpoint = cols.next();
            let fstype = cols.next();
            if mountpoint == Some("/nix/.ro-store") && fstype == Some("9p") {
                return Some(QEMU_VM_HARDWARE_NIX.to_string());
            }
        }
    }

    None
}

pub fn collect_hardware_summary() -> (String, HardwareSummary) {
    let sys = System::new_all();
    let hostname = System::host_name().unwrap_or_else(|| "unknown-node".to_string());
    let cpu_model = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let summary = HardwareSummary {
        arch: std::env::consts::ARCH.to_string(),
        cpu_model,
        cpu_cores: sys.cpus().len() as u32,
        total_ram_mb: sys.total_memory() / (1024 * 1024),
        os_version: System::long_os_version().unwrap_or_else(|| "Linux".to_string()),
    };

    (hostname, summary)
}

pub fn read_active_generation() -> String {
    match std::fs::read_link("/run/current-system") {
        Ok(target) => target.to_string_lossy().into_owned(),
        Err(_) => "unmanaged".to_string(),
    }
}

pub struct TelemetryCollector {
    sys: System,
    disks: Disks,
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_cpu_all();
        let disks = Disks::new_with_refreshed_list();
        Self { sys, disks }
    }

    pub fn collect(&mut self) -> NodeTelemetry {
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.disks.refresh(false);

        let (disk_used_gb, disk_total_gb) = self
            .disks
            .iter()
            .find(|d| d.mount_point() == Path::new("/"))
            .map(|d| {
                let total = d.total_space() as f32 / 1_073_741_824.0;
                let avail = d.available_space() as f32 / 1_073_741_824.0;
                ((total - avail).max(0.0), total)
            })
            .unwrap_or((0.0, 0.0));

        NodeTelemetry {
            cpu_percent: self.sys.global_cpu_usage(),
            ram_used_mb: self.sys.used_memory() / (1024 * 1024),
            ram_total_mb: self.sys.total_memory() / (1024 * 1024),
            disk_used_gb,
            disk_total_gb,
            uptime_secs: System::uptime(),
            active_generation: read_active_generation(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_hardware_prefers_deskix_over_nixos_config() {
        let dir = std::env::temp_dir().join(format!("deskix-hw-test-prio-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let deskix_hw = dir.join("deskix-hw.nix");
        let nixos_hw = dir.join("nixos-hw.nix");
        let mounts = dir.join("mounts");
        fs::write(&deskix_hw, "{ ... }: { networking.domain = \"deskix\"; }\n").unwrap();
        fs::write(&nixos_hw, "{ ... }: { networking.domain = \"nixos\"; }\n").unwrap();
        fs::write(&mounts, "nix-store /nix/.ro-store 9p ro 0 0\n").unwrap();

        let got = capture_hardware_nix_from(&deskix_hw, &nixos_hw, &mounts).unwrap();
        assert!(got.contains("deskix"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_hardware_reads_nixos_hardware_configuration() {
        let dir = std::env::temp_dir().join(format!("deskix-hw-test-nixos-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let deskix_hw = dir.join("missing.nix");
        let nixos_hw = dir.join("hardware-configuration.nix");
        let mounts = dir.join("mounts");
        fs::write(&nixos_hw, "{ ... }: { boot.loader.systemd-boot.enable = true; }\n").unwrap();
        fs::write(&mounts, "tmpfs /tmp tmpfs rw 0 0\n").unwrap();

        let got = capture_hardware_nix_from(&deskix_hw, &nixos_hw, &mounts).unwrap();
        assert!(got.contains("systemd-boot"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_hardware_falls_back_to_qemu_9p_mount() {
        let dir = std::env::temp_dir().join(format!("deskix-hw-test-qemu-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let deskix_hw = dir.join("missing1.nix");
        let nixos_hw = dir.join("missing2.nix");
        let mounts = dir.join("mounts");
        fs::write(&mounts, "nix-store /nix/.ro-store 9p ro,relatime 0 0\n").unwrap();

        let got = capture_hardware_nix_from(&deskix_hw, &nixos_hw, &mounts).unwrap();
        assert!(got.contains("qemu-vm.nix"));
        assert!(got.contains("boot.loader.grub.enable = false"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_hardware_returns_none_when_unavailable() {
        let dir = std::env::temp_dir().join(format!("deskix-hw-test-none-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let deskix_hw = dir.join("missing1.nix");
        let nixos_hw = dir.join("missing2.nix");
        let mounts = dir.join("mounts");
        fs::write(&mounts, "proc /proc proc rw 0 0\n").unwrap();

        assert!(capture_hardware_nix_from(&deskix_hw, &nixos_hw, &mounts).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
