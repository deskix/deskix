use crate::config::{NodeConfig, load_or_create_keypair, save_node_config};
use crate::telemetry::{capture_hardware_nix, collect_hardware_summary};
use deskix_lib::{BindPollResponse, BindRequest, BindResponse, BindStatus};
use std::path::Path;
use std::time::Duration;
use tracing::{error, info};

pub fn normalize_server_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

pub async fn run_bind(server: &str, data_dir: &Path) -> Result<(), String> {
    let server_url = normalize_server_url(server);

    if data_dir.join("node.json").exists() {
        return Err(format!(
            "{} already exists: this node is already bound.",
            data_dir.join("node.json").display()
        ));
    }

    let kp = load_or_create_keypair(data_dir)?;
    let (hostname, hardware) = collect_hardware_summary();

    let client = reqwest::Client::new();
    let req = BindRequest {
        hostname: hostname.clone(),
        public_key: kp.public_key,
        hardware,
        hardware_nix: capture_hardware_nix().unwrap_or_default(),
    };

    let resp = client
        .post(format!("{server_url}/api/bind"))
        .json(&req)
        .send()
        .await
        .map_err(|e| format!("failed to reach server: {e}"))?;

    if !resp.status().is_success() {
        let txt = resp.text().await.unwrap_or_default();
        return Err(format!("server rejected bind request: {txt}"));
    }

    let bind: BindResponse = resp
        .json()
        .await
        .map_err(|e| format!("invalid bind response: {e}"))?;

    let formatted_code = format!(
        "{} {}",
        &bind.bind_code[..3],
        &bind.bind_code[3..]
    );

    println!("\n==========================================");
    println!("  Deskix Node Bind Request");
    println!("  Hostname  : {hostname}");
    println!("  Bind Code : {formatted_code}");
    println!("  Approve this machine in your Deskix UI.");
    println!("==========================================\n");

    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;

        let poll_resp = match client
            .get(format!("{server_url}/api/bind/{}", bind.binding_id))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                error!(?e, "poll failed, retrying...");
                continue;
            }
        };

        let Ok(poll) = poll_resp.json::<BindPollResponse>().await else {
            continue;
        };

        match poll.status {
            BindStatus::Pending => continue,
            BindStatus::Bound => {
                let node_id = poll.node_id.ok_or("missing node_id from server")?;
                let group_id = poll.group_id.unwrap_or_else(|| "default".to_string());

                save_node_config(
                    data_dir,
                    &NodeConfig {
                        server_url: server_url.clone(),
                        node_id: node_id.clone(),
                        group_id,
                        signing_pub: poll.signing_pub.unwrap_or_default(),
                        cache_pub: poll.cache_pub.unwrap_or_default(),
                        cache_token: poll.cache_token.unwrap_or_default(),
                    },
                )?;

                info!(%node_id, "Node bound successfully!");
                if data_dir == Path::new("/var/lib/deskix") && try_start_systemd_service() {
                    println!("Node bound! Started deskix-node.service.");
                } else {
                    println!(
                        "Node bound! Run `deskix service --data-dir {}` to start streaming.",
                        data_dir.display()
                    );
                }
                return Ok(());
            }
            BindStatus::Rejected => return Err("bind request was rejected by administrator".into()),
            BindStatus::Expired => return Err("bind request expired (10m timeout)".into()),
        }
    }
}

fn try_start_systemd_service() -> bool {
    let has_unit = std::process::Command::new("systemctl")
        .args(["cat", "deskix-node.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !has_unit {
        return false;
    }

    std::process::Command::new("systemctl")
        .args(["start", "deskix-node.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_server_url() {
        assert_eq!(
            normalize_server_url("10.0.2.2:8080"),
            "http://10.0.2.2:8080"
        );
        assert_eq!(
            normalize_server_url("http://10.0.2.2:8080/"),
            "http://10.0.2.2:8080"
        );
        assert_eq!(
            normalize_server_url("https://deskix.example.com///"),
            "https://deskix.example.com"
        );
    }
}
