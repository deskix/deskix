use crate::config::{load_node_config, load_or_create_keypair};
use crate::telemetry::TelemetryCollector;
use deskix_lib::{NodeMessage, ServerMessage, crypto::sign_hex};
use futures_util::{SinkExt, StreamExt};
use std::path::Path;
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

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
    let cfg = load_node_config(data_dir)?;
    let kp = load_or_create_keypair(data_dir)?;
    let ws_url = to_ws_url(&cfg.server_url);

    let mut collector = TelemetryCollector::new();
    let mut backoff = Duration::from_secs(1);

    loop {
        info!(%ws_url, node_id = %cfg.node_id, "connecting to Deskix server...");
        match connect_and_serve(&ws_url, &cfg.node_id, &kp.secret_key, &mut collector).await {
            Ok(()) => {
                warn!("WebSocket closed cleanly; reconnecting...");
                backoff = Duration::from_secs(1);
            }
            Err(e) => {
                error!(%e, "connection failed; retrying in {}s", backoff.as_secs());
            }
        }

        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

async fn connect_and_serve(
    ws_url: &str,
    node_id: &str,
    secret_key: &str,
    collector: &mut TelemetryCollector,
) -> Result<(), String> {
    let (ws_stream, _) = connect_async(ws_url)
        .await
        .map_err(|e| format!("ws connect: {e}"))?;

    let (mut ws_tx, mut ws_rx) = ws_stream.split();

    // 1. Expect AuthChallenge
    let first = ws_rx
        .next()
        .await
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
        node_id: node_id.to_string(),
        signature,
    })
    .unwrap();

    ws_tx
        .send(Message::text(auth_resp))
        .await
        .map_err(|e| format!("send auth: {e}"))?;

    // 3. Confirm AuthOk
    let ack = ws_rx
        .next()
        .await
        .ok_or("closed before auth ack")?
        .map_err(|e| format!("ws read: {e}"))?;
    let ack_txt = ack.to_text().map_err(|e| format!("utf8: {e}"))?;
    match serde_json::from_str::<ServerMessage>(ack_txt) {
        Ok(ServerMessage::AuthOk { .. }) => info!("authenticated with dserver!"),
        Ok(ServerMessage::AuthError { reason }) => return Err(format!("auth rejected: {reason}")),
        _ => return Err("unexpected auth response from server".into()),
    }

    // Brief warm-up so first CPU reading has a baseline diff
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut ticker = tokio::time::interval(Duration::from_secs(5));

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let telemetry = collector.collect();
                let json = serde_json::to_string(&NodeMessage::Heartbeat(telemetry)).unwrap();
                if ws_tx.send(Message::text(json)).await.is_err() {
                    return Err("heartbeat send failed".into());
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(msg) = serde_json::from_str::<ServerMessage>(txt.as_str()) {
                            tracing::debug!(?msg, "received server message");
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => return Ok(()),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(format!("ws error: {e}")),
                }
            }
        }
    }
}
