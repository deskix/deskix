use deskix_lib::{HardwareSummary, NodeTelemetry};
use std::path::Path;
use sysinfo::{Disks, System};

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
