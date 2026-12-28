use crate::config::{
    NodeConfig, clear_node_binding, clear_pending_alert, load_node_config, load_or_create_keypair,
    load_pending_alert, save_node_config,
};
use crate::deploy::{self, DeployOutcome, DeployRequest, StartupRecovery};
use crate::secrets;
use crate::telemetry::{TelemetryCollector, read_active_generation};
use deskix_lib::{LogChunk, NodeMessage, ServerMessage, crypto::sign_hex};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify, mpsc};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

enum SessionEnd {
    Disconnected,
    ReconnectNow,
    Revoked(String),
}

fn handle_revocation(data_dir: &Path, reason: &str) {
    warn!(%reason, "node revoked by server; wiping RAM secrets and local binding");
    let dir = secrets::secrets_dir();
    let require_tmpfs = std::env::var_os("DESKIX_SECRETS_DIR").is_none();
    match secrets::clear_secrets(&dir, require_tmpfs) {
        Ok(removed) => info!(removed, dir = %dir.display(), "cleared RAM secrets"),
        Err(e) => error!(%e, "failed to clear RAM secrets on revocation"),
    }
    clear_node_binding(data_dir);
}

async fn send_ws<S>(ws_tx: &mut S, text: String) -> Result<(), String>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    match tokio::time::timeout(Duration::from_secs(10), ws_tx.send(Message::text(text))).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(format!("ws send: {e}")),
        Err(_) => Err("ws send timeout".into()),
    }
}

fn to_ws_url(http_url: &str) -> String {
    let base = http_url.trim_end_matches('/');
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}/ws/node")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}/ws/node")
    } else {
        format!("ws://{base}/ws/node")
    }
}

pub async fn run_service(data_dir: &Path) -> Result<(), String> {
    let mut cfg = load_node_config(data_dir)?;
    let kp = load_or_create_keypair(data_dir)?;
    let ws_url = to_ws_url(&cfg.server_url);

    let deploy_lock = Arc::new(Mutex::new(()));
    let rolled_back_ids = Arc::new(Mutex::new(HashSet::<String>::new()));
    let reconnect_notify = Arc::new(Notify::new());

    // Finish or revert any interrupted probation before reconnecting to dserver.
    let mut pending_health_ack: Option<(String, String)> = None;
    match deploy::recover_probation_on_startup(data_dir, &cfg).await {
        StartupRecovery::Promoted {
            generation_id,
            store_path,
        } => {
            pending_health_ack = Some((generation_id, store_path));
        }
        StartupRecovery::RolledBack(alert) => {
            rolled_back_ids.lock().await.insert(alert.generation_id);
        }
        StartupRecovery::None | StartupRecovery::Rebooting => {}
    }

    let mut collector = TelemetryCollector::new();
    let mut backoff = Duration::from_secs(1);

    loop {
        info!(%ws_url, node_id = %cfg.node_id, "connecting to Deskix server...");
        match connect_and_serve(
            &ws_url,
            data_dir,
            &mut cfg,
            &kp.secret_key,
            &mut collector,
            &deploy_lock,
            &rolled_back_ids,
            &reconnect_notify,
            &mut pending_health_ack,
        )
        .await
        {
            Ok(SessionEnd::Disconnected) => {
                warn!("WebSocket closed cleanly; reconnecting...");
                backoff = Duration::from_secs(1);
            }
            Ok(SessionEnd::ReconnectNow) => {
                info!("reconnecting immediately after rollback");
                backoff = Duration::from_secs(1);
                continue;
            }
            Ok(SessionEnd::Revoked(reason)) => {
                warn!(%reason, "exiting dnode service after revocation");
                return Ok(());
            }
            Err(e) => {
                error!(%e, "connection failed; retrying in {}s", backoff.as_secs());
            }
        }

        tokio::select! {
            _ = tokio::time::sleep(backoff) => {
                backoff = (backoff * 2).min(Duration::from_secs(30));
            }
            _ = reconnect_notify.notified() => {
                backoff = Duration::from_secs(1);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn connect_and_serve(
    ws_url: &str,
    data_dir: &Path,
    cfg: &mut NodeConfig,
    secret_key: &str,
    collector: &mut TelemetryCollector,
    deploy_lock: &Arc<Mutex<()>>,
    rolled_back_ids: &Arc<Mutex<HashSet<String>>>,
    reconnect_notify: &Arc<Notify>,
    pending_health_ack: &mut Option<(String, String)>,
) -> Result<SessionEnd, String> {
    let (ws_stream, _) = tokio::select! {
        res = tokio::time::timeout(Duration::from_secs(10), connect_async(ws_url)) => {
            match res {
                Ok(Ok(pair)) => pair,
                Ok(Err(e)) => return Err(format!("ws connect: {e}")),
                Err(_) => return Err("ws connect timeout".into()),
            }
        }
        _ = reconnect_notify.notified() => {
            return Ok(SessionEnd::ReconnectNow);
        }
    };

    let (mut ws_tx, mut ws_rx) = ws_stream.split();

    // 1. Expect AuthChallenge
    let first = tokio::time::timeout(Duration::from_secs(10), ws_rx.next())
        .await
        .map_err(|_| "timeout waiting for auth challenge")?
        .ok_or("closed before auth challenge")?
        .map_err(|e| format!("ws read: {e}"))?;

    let challenge_txt = first.to_text().map_err(|e| format!("utf8: {e}"))?;
    let ServerMessage::AuthChallenge { nonce } =
        serde_json::from_str(challenge_txt).map_err(|e| format!("bad challenge: {e}"))?
    else {
        return Err("expected auth_challenge".into());
    };

    // 2. Sign nonce and reply
    let signature = sign_hex(secret_key, nonce.as_bytes()).map_err(|e| e.to_string())?;
    let auth_resp = serde_json::to_string(&NodeMessage::AuthResponse {
        node_id: cfg.node_id.clone(),
        signature,
    })
    .unwrap();

    send_ws(&mut ws_tx, auth_resp).await?;

    // 3. Confirm AuthOk and enforce TOFU key pinning
    let ack = tokio::time::timeout(Duration::from_secs(10), ws_rx.next())
        .await
        .map_err(|_| "timeout waiting for auth ack")?
        .ok_or("closed before auth ack")?
        .map_err(|e| format!("ws read: {e}"))?;
    let ack_txt = ack.to_text().map_err(|e| format!("utf8: {e}"))?;
    match serde_json::from_str::<ServerMessage>(ack_txt) {
        Ok(ServerMessage::AuthOk {
            signing_pub,
            cache_pub,
            ..
        }) => {
            info!("authenticated with dserver!");
            let mut changed = false;
            if let Some(sp) = signing_pub.filter(|s| !s.is_empty()) {
                if cfg.signing_pub.is_empty() {
                    cfg.signing_pub = sp;
                    changed = true;
                } else if cfg.signing_pub != sp {
                    error!("server signing_pub does not match pinned key; keeping pinned key");
                }
            }
            if let Some(cp) = cache_pub.filter(|s| !s.is_empty()) {
                if cfg.cache_pub.is_empty() {
                    cfg.cache_pub = cp;
                    changed = true;
                } else if cfg.cache_pub != cp {
                    error!("server cache_pub does not match pinned key; keeping pinned key");
                }
            }
            if changed
                && let Err(e) = save_node_config(data_dir, cfg)
            {
                warn!(%e, "failed to persist pinned server keys");
            }
        }
        Ok(ServerMessage::Revoke { reason }) => {
            handle_revocation(data_dir, &reason);
            return Ok(SessionEnd::Revoked(reason));
        }
        Ok(ServerMessage::AuthError { reason }) => return Err(format!("auth rejected: {reason}")),
        _ => return Err("unexpected auth response from server".into()),
    }

    // Flush any deferred rollback alert or startup-recovered health ack before normal loop.
    // Keep pending_alert.json until the server replies with Pong confirming the TCP stream is live.
    let mut awaiting_rollback_ack = false;
    let mut awaiting_pong_since: Option<Instant> = None;

    if let Some(alert) = load_pending_alert(data_dir) {
        let msg = NodeMessage::RollbackAlert {
            generation_id: alert.generation_id.clone(),
            failed_store_path: alert.failed_store_path,
            reverted_store_path: alert.reverted_store_path,
            reason: alert.reason,
        };
        let json = serde_json::to_string(&msg).unwrap();
        send_ws(&mut ws_tx, json).await?;
        let ping_json = serde_json::to_string(&NodeMessage::Ping).unwrap();
        send_ws(&mut ws_tx, ping_json).await?;
        rolled_back_ids.lock().await.insert(alert.generation_id);
        awaiting_rollback_ack = true;
        awaiting_pong_since = Some(Instant::now());
    }
    if let Some((generation_id, store_path)) = pending_health_ack.take() {
        let msg = NodeMessage::HealthAck {
            generation_id: generation_id.clone(),
            store_path: store_path.clone(),
        };
        let json = serde_json::to_string(&msg).unwrap();
        if send_ws(&mut ws_tx, json).await.is_err() {
            *pending_health_ack = Some((generation_id, store_path));
            return Err("failed to flush startup health ack".into());
        }
    }
    if let Some(hardware_nix) = crate::telemetry::capture_hardware_nix() {
        let msg = NodeMessage::HardwareReport { hardware_nix };
        let json = serde_json::to_string(&msg).unwrap();
        let _ = send_ws(&mut ws_tx, json).await;
    }

    let (out_tx, mut out_rx) = mpsc::channel::<NodeMessage>(128);

    // Brief warm-up so first CPU reading has a baseline diff
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    let mut ping_ticker = tokio::time::interval(Duration::from_secs(15));
    ping_ticker.tick().await; // skip immediate first tick

    loop {
        tokio::select! {
            outgoing = out_rx.recv() => {
                if let Some(msg) = outgoing {
                    let is_rollback = matches!(msg, NodeMessage::RollbackAlert { .. });
                    let json = serde_json::to_string(&msg).unwrap();
                    send_ws(&mut ws_tx, json).await?;
                    if is_rollback {
                        let ping_json = serde_json::to_string(&NodeMessage::Ping).unwrap();
                        send_ws(&mut ws_tx, ping_json).await?;
                        awaiting_rollback_ack = true;
                        awaiting_pong_since = Some(Instant::now());
                    }
                }
            }
            _ = ticker.tick() => {
                let telemetry = collector.collect();
                let json = serde_json::to_string(&NodeMessage::Heartbeat(telemetry)).unwrap();
                send_ws(&mut ws_tx, json).await?;
            }
            _ = ping_ticker.tick() => {
                if let Some(sent_at) = awaiting_pong_since
                    && sent_at.elapsed() >= Duration::from_secs(15)
                {
                    return Err("websocket ping timeout".into());
                }
                let ping_json = serde_json::to_string(&NodeMessage::Ping).unwrap();
                send_ws(&mut ws_tx, ping_json).await?;
                if awaiting_pong_since.is_none() {
                    awaiting_pong_since = Some(Instant::now());
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        match serde_json::from_str::<ServerMessage>(txt.as_str()) {
                            Ok(ServerMessage::Pong) => {
                                awaiting_pong_since = None;
                                if awaiting_rollback_ack {
                                    clear_pending_alert(data_dir);
                                    awaiting_rollback_ack = false;
                                }
                            }
                            Ok(ServerMessage::SecretEnvelope { secrets: items, .. }) => {
                                let dir = secrets::secrets_dir();
                                let require_tmpfs = std::env::var_os("DESKIX_SECRETS_DIR").is_none();
                                match secrets::apply_secrets(&dir, &items, require_tmpfs) {
                                    Ok(count) => info!(count, dir = %dir.display(), "applied secrets envelope"),
                                    Err(e) => error!(%e, "failed to apply secrets envelope"),
                                }
                            }
                            Ok(ServerMessage::DeployCommand {
                                generation_id,
                                store_path,
                                signature,
                                reboot_required,
                                cache_url,
                            }) => {
                                if rolled_back_ids.lock().await.contains(&generation_id) {
                                    warn!(%generation_id, "ignoring deploy for already rolled-back generation");
                                    continue;
                                }
                                let lock = Arc::clone(deploy_lock);
                                let rb_ids = Arc::clone(rolled_back_ids);
                                let notify = Arc::clone(reconnect_notify);
                                let tx = out_tx.clone();
                                let ddir = data_dir.to_path_buf();
                                let cfg_clone = cfg.clone();
                                let req = DeployRequest {
                                    generation_id: generation_id.clone(),
                                    store_path: store_path.clone(),
                                    signature,
                                    reboot_required,
                                    cache_url,
                                };
                                tokio::spawn(async move {
                                    let _guard = lock.lock().await;
                                    let log_tx = tx.clone();
                                    let job_id = req.generation_id.clone();
                                    let log_fn = move |stream: &str, line: &str| {
                                        let _ = log_tx.try_send(NodeMessage::LogChunk(LogChunk {
                                            job_id: job_id.clone(),
                                            stream: stream.to_string(),
                                            line: line.to_string(),
                                        }));
                                    };

                                    match deploy::execute_deploy(&ddir, &cfg_clone, &req, &log_fn).await {
                                        Ok(DeployOutcome::Promoted) => {
                                            let _ = tx.send(NodeMessage::HealthAck {
                                                generation_id: req.generation_id,
                                                store_path: req.store_path,
                                            }).await;
                                        }
                                        Ok(DeployOutcome::RolledBack {
                                            failed_store_path,
                                            reverted_store_path,
                                            reason,
                                        }) => {
                                            rb_ids.lock().await.insert(req.generation_id.clone());
                                            if tx
                                                .send(NodeMessage::RollbackAlert {
                                                    generation_id: req.generation_id,
                                                    failed_store_path,
                                                    reverted_store_path,
                                                    reason,
                                                })
                                                .await
                                                .is_err()
                                            {
                                                notify.notify_one();
                                            }
                                        }
                                        Ok(DeployOutcome::Rebooting) => {
                                            info!(generation_id = %req.generation_id, "rebooting into candidate generation");
                                        }
                                        Err(reason) => {
                                            error!(generation_id = %req.generation_id, %reason, "deployment rejected");
                                            log_fn("stderr", &reason);
                                            let _ = tx.send(NodeMessage::RollbackAlert {
                                                generation_id: req.generation_id,
                                                failed_store_path: req.store_path,
                                                reverted_store_path: read_active_generation(),
                                                reason,
                                            }).await;
                                        }
                                    }
                                });
                            }
                            Ok(ServerMessage::Revoke { reason }) => {
                                handle_revocation(data_dir, &reason);
                                return Ok(SessionEnd::Revoked(reason));
                            }
                            Ok(msg) => tracing::debug!(?msg, "received server message"),
                            Err(e) => warn!(?e, "invalid server websocket message"),
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => return Ok(SessionEnd::Disconnected),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(format!("ws error: {e}")),
                }
            }
        }
    }
}
