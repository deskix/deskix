use crate::builder::{configured_cache_url, is_placeholder_or_empty_hardware};
use crate::state::{AppState, unix_now};
use axum::{
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
};
use deskix_lib::{
    NodeMessage, SecretItem, ServerMessage,
    crypto::{generate_nonce_hex, verify_hex},
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use sqlx::Row;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tracing::{info, warn};

#[derive(Deserialize, Default)]
pub struct LogStreamQuery {
    pub job_id: Option<String>,
}

pub async fn logs_ws_handler(
    ws: WebSocketUpgrade,
    Query(q): Query<LogStreamQuery>,
    State(state): State<AppState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_logs_socket(socket, state, q.job_id))
}

async fn handle_logs_socket(mut socket: WebSocket, state: AppState, job_filter: Option<String>) {
    let mut rx = state.log_tx.subscribe();
    loop {
        tokio::select! {
            chunk = rx.recv() => {
                match chunk {
                    Ok(item) => {
                        if let Some(ref wanted) = job_filter
                            && item.job_id != *wanted
                        {
                            continue;
                        }
                        if let Ok(json) = serde_json::to_string(&item)
                            && socket.send(Message::Text(json.into())).await.is_err()
                        {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

pub async fn push_secrets_to_node(state: &AppState, node_id: &str, send_if_empty: bool) {
    let Some(node_row) = sqlx::query("SELECT group_id FROM nodes WHERE id = ?")
        .bind(node_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
    else {
        return;
    };
    let group_id: String = node_row.get("group_id");

    let rows = match sqlx::query(
        "SELECT scope_type, name, nonce_hex, ciphertext_hex
         FROM secrets
         WHERE (scope_type = 'org' AND scope_id = 'default')
            OR (scope_type = 'group' AND scope_id = ?)
            OR (scope_type = 'node' AND scope_id = ?)",
    )
    .bind(&group_id)
    .bind(node_id)
    .fetch_all(&state.db)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!(%node_id, ?e, "failed to load secrets for node");
            return;
        }
    };

    // Precedence: org -> group -> node (more specific overrides broader).
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    let mut group_overrides: Vec<(String, String)> = Vec::new();
    let mut node_overrides: Vec<(String, String)> = Vec::new();
    for row in rows {
        let scope_type: String = row.get("scope_type");
        let name: String = row.get("name");
        let nonce_hex: String = row.get("nonce_hex");
        let ciphertext_hex: String = row.get("ciphertext_hex");
        let Ok(plain) = state.keys.decrypt_secret(&nonce_hex, &ciphertext_hex) else {
            warn!(%node_id, %name, "failed to decrypt secret");
            continue;
        };
        let Ok(value) = String::from_utf8(plain) else {
            warn!(%node_id, %name, "secret is not valid UTF-8");
            continue;
        };
        match scope_type.as_str() {
            "node" => node_overrides.push((name, value)),
            "group" => group_overrides.push((name, value)),
            _ => {
                merged.insert(name, value);
            }
        }
    }
    for (name, value) in group_overrides {
        merged.insert(name, value);
    }
    for (name, value) in node_overrides {
        merged.insert(name, value);
    }

    if merged.is_empty() && !send_if_empty {
        return;
    }

    let secrets: Vec<SecretItem> = merged
        .into_iter()
        .map(|(name, value)| SecretItem { name, value })
        .collect();

    let tx = {
        let live = state.live_nodes.read().await;
        live.get(node_id).cloned()
    };
    if let Some(tx) = tx {
        let _ = tx
            .send(ServerMessage::SecretEnvelope {
                scope_type: "node".into(),
                scope_id: node_id.to_string(),
                secrets,
            })
            .await;
    }
}

pub async fn push_desired_generation_if_needed(state: &AppState, node_id: &str) {
    let Some(node_row) = sqlx::query(
        "SELECT current_store_path, desired_store_path, hardware_nix FROM nodes WHERE id = ?",
    )
    .bind(node_id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten() else {
        return;
    };

    let hardware_nix: String = node_row.get("hardware_nix");
    if is_placeholder_or_empty_hardware(&hardware_nix) {
        return;
    }

    let current: String = node_row.get("current_store_path");
    let desired: String = node_row.get("desired_store_path");
    if desired.is_empty() || desired == current {
        return;
    }

    let Some(gen_row) = sqlx::query(
        "SELECT id, closure_signature FROM generations
         WHERE store_path = ? AND status IN ('ready', 'deployed') AND closure_signature != ''
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&desired)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten() else {
        return;
    };

    let generation_id: String = gen_row.get("id");
    let signature: String = gen_row.get("closure_signature");
    let cache_url = configured_cache_url();

    let tx = {
        let live = state.live_nodes.read().await;
        live.get(node_id).cloned()
    };
    if let Some(tx) = tx {
        let _ = tx
            .send(ServerMessage::DeployCommand {
                generation_id,
                store_path: desired,
                signature,
                reboot_required: false,
                cache_url,
            })
            .await;
    }
}

pub async fn push_secrets_for_scope(state: &AppState, scope_type: &str, scope_id: &str) {
    match scope_type {
        "org" => {
            let rows = sqlx::query("SELECT id FROM nodes")
                .fetch_all(&state.db)
                .await
                .unwrap_or_default();
            for row in rows {
                let nid: String = row.get("id");
                push_secrets_to_node(state, &nid, true).await;
            }
        }
        "node" => push_secrets_to_node(state, scope_id, true).await,
        "group" => {
            let rows = sqlx::query("SELECT id FROM nodes WHERE group_id = ?")
                .bind(scope_id)
                .fetch_all(&state.db)
                .await
                .unwrap_or_default();
            for row in rows {
                let nid: String = row.get("id");
                push_secrets_to_node(state, &nid, true).await;
            }
        }
        _ => {}
    }
}

const NODE_IDLE_TIMEOUT: Duration = Duration::from_secs(12);
const WS_SEND_TIMEOUT: Duration = Duration::from_secs(5);

async fn remove_if_same_session(
    state: &AppState,
    node_id: &str,
    weak_tx: &mpsc::WeakSender<ServerMessage>,
) -> bool {
    let mut live = state.live_nodes.write().await;
    if let Some(our_tx) = weak_tx.upgrade()
        && live.get(node_id).is_some_and(|cur| cur.same_channel(&our_tx))
    {
        live.remove(node_id);
        true
    } else {
        false
    }
}

pub async fn node_ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_node_socket(socket, state))
}

async fn handle_node_socket(socket: WebSocket, state: AppState) {
    handle_node_socket_with_timeout(socket, state, NODE_IDLE_TIMEOUT).await;
}

async fn handle_node_socket_with_timeout(
    socket: WebSocket,
    state: AppState,
    idle_timeout: Duration,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();

    let Ok(nonce) = generate_nonce_hex() else {
        return;
    };

    let challenge_json = serde_json::to_string(&ServerMessage::AuthChallenge {
        nonce: nonce.clone(),
    })
    .unwrap();

    if ws_tx.send(Message::Text(challenge_json.into())).await.is_err() {
        return;
    }

    // Wait up to 10s for signed AuthResponse
    let auth_frame = tokio::time::timeout(Duration::from_secs(10), ws_rx.next()).await;
    let Some(Ok(Message::Text(raw_text))) = auth_frame.ok().flatten() else {
        return;
    };

    let Ok(NodeMessage::AuthResponse { node_id, signature }) =
        serde_json::from_str::<NodeMessage>(raw_text.as_str())
    else {
        let _ = send_msg(
            &mut ws_tx,
            &ServerMessage::AuthError {
                reason: "expected auth_response".into(),
            },
        )
        .await;
        return;
    };

    let row = match sqlx::query("SELECT public_key FROM nodes WHERE id = ?")
        .bind(&node_id)
        .fetch_optional(&state.db)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            if let Ok(Some(rev)) = sqlx::query(
                "SELECT public_key, reason FROM revoked_keys WHERE node_id = ?",
            )
            .bind(&node_id)
            .fetch_optional(&state.db)
            .await
            {
                let rev_pub: String = rev.get("public_key");
                if verify_hex(&rev_pub, nonce.as_bytes(), &signature).is_ok() {
                    let reason: String = rev.get("reason");
                    let msg_reason = if reason.trim().is_empty() {
                        "node revoked".to_string()
                    } else {
                        reason
                    };
                    let _ = send_msg(
                        &mut ws_tx,
                        &ServerMessage::Revoke { reason: msg_reason },
                    )
                    .await;
                    let _ = ws_tx.send(Message::Close(None)).await;
                    info!(%node_id, "sent revoke directive to revoked node on reconnect");
                    return;
                }
            }
            let _ = send_msg(
                &mut ws_tx,
                &ServerMessage::AuthError {
                    reason: "unknown or unbound node".into(),
                },
            )
            .await;
            return;
        }
        Err(_) => {
            let _ = send_msg(
                &mut ws_tx,
                &ServerMessage::AuthError {
                    reason: "unknown or unbound node".into(),
                },
            )
            .await;
            return;
        }
    };

    let public_key: String = row.get("public_key");
    if verify_hex(&public_key, nonce.as_bytes(), &signature).is_err() {
        warn!(%node_id, "node failed Ed25519 signature check");
        let _ = send_msg(
            &mut ws_tx,
            &ServerMessage::AuthError {
                reason: "invalid signature".into(),
            },
        )
        .await;
        return;
    }

    if send_msg(
        &mut ws_tx,
        &ServerMessage::AuthOk {
            node_id: node_id.clone(),
            signing_pub: Some(state.keys.org_signing.public_key.clone()),
            cache_pub: Some(state.keys.cache_pub.clone()),
        },
    )
    .await
    .is_err()
    {
        return;
    }

    let (tx, mut rx) = mpsc::channel::<ServerMessage>(32);
    let weak_tx = tx.downgrade();
    state.live_nodes.write().await.insert(node_id.clone(), tx);

    let _ = sqlx::query("UPDATE nodes SET status = 'online', last_seen = ? WHERE id = ?")
        .bind(unix_now())
        .bind(&node_id)
        .execute(&state.db)
        .await;

    push_secrets_to_node(&state, &node_id, false).await;
    push_desired_generation_if_needed(&state, &node_id).await;

    info!(%node_id, "node connected over WebSocket");

    let mut last_rx = tokio::time::Instant::now();
    let check_step = (idle_timeout / 4).clamp(Duration::from_millis(50), Duration::from_secs(2));
    let mut liveness_ticker = tokio::time::interval(check_step);
    liveness_ticker.tick().await; // skip immediate first tick

    loop {
        tokio::select! {
            _ = liveness_ticker.tick() => {
                if last_rx.elapsed() >= idle_timeout {
                    warn!(%node_id, "node websocket idle timeout; marking offline");
                    break;
                }
            }
            outgoing = rx.recv() => {
                match outgoing {
                    Some(msg) => {
                        let is_revoke = matches!(msg, ServerMessage::Revoke { .. });
                        if send_msg(&mut ws_tx, &msg).await.is_err() {
                            break;
                        }
                        if is_revoke {
                            let _ = ws_tx.send(Message::Close(None)).await;
                            break;
                        }
                    }
                    None => break, // Channel closed (e.g. node deleted/revoked or replaced by reconnect)
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        last_rx = tokio::time::Instant::now();
                        match serde_json::from_str::<NodeMessage>(text.as_str()) {
                            Ok(NodeMessage::Heartbeat(telemetry)) => {
                                let tel_json = serde_json::to_string(&telemetry).unwrap_or_else(|_| "{}".into());
                                let _ = sqlx::query(
                                    "UPDATE nodes
                                     SET status = 'online',
                                         last_seen = ?,
                                         current_store_path = ?,
                                         telemetry_json = ?
                                     WHERE id = ?"
                                )
                                .bind(unix_now())
                                .bind(&telemetry.active_generation)
                                .bind(&tel_json)
                                .bind(&node_id)
                                .execute(&state.db)
                                .await;
                            }
                            Ok(NodeMessage::HealthAck { generation_id, store_path }) => {
                                let _ = sqlx::query(
                                    "UPDATE nodes SET current_store_path = ? WHERE id = ?"
                                )
                                .bind(&store_path)
                                .bind(&node_id)
                                .execute(&state.db)
                                .await;
                                let _ = sqlx::query(
                                    "UPDATE generations SET status = 'deployed' WHERE id = ?"
                                )
                                .bind(&generation_id)
                                .execute(&state.db)
                                .await;
                                state
                                    .record_audit(&node_id, "node.health_ack", &generation_id, &store_path)
                                    .await;
                            }
                            Ok(NodeMessage::RollbackAlert {
                                generation_id,
                                failed_store_path,
                                reverted_store_path,
                                reason,
                            }) => {
                                let _ = sqlx::query(
                                    "UPDATE generations SET status = 'rolled_back', error_message = ? WHERE id = ?"
                                )
                                .bind(&reason)
                                .bind(&generation_id)
                                .execute(&state.db)
                                .await;
                                let _ = sqlx::query(
                                    "UPDATE nodes SET current_store_path = ?, desired_store_path = ? WHERE id = ?"
                                )
                                .bind(&reverted_store_path)
                                .bind(&reverted_store_path)
                                .bind(&node_id)
                                .execute(&state.db)
                                .await;
                                let rollback_line = format!(
                                    "rollback: reverted to {reverted_store_path} ({reason})"
                                );
                                append_generation_log(&state.db, &generation_id, &rollback_line)
                                    .await;
                                let _ = state.log_tx.send(deskix_lib::LogChunk {
                                    job_id: generation_id.clone(),
                                    stream: "stderr".into(),
                                    line: rollback_line,
                                });
                                state
                                    .record_audit(
                                        &node_id,
                                        "node.rollback",
                                        &generation_id,
                                        &format!("{failed_store_path} -> {reverted_store_path}: {reason}"),
                                    )
                                    .await;
                            }
                            Ok(NodeMessage::LogChunk(chunk)) => {
                                append_generation_log(&state.db, &chunk.job_id, &chunk.line).await;
                                let _ = state.log_tx.send(chunk);
                            }
                            Ok(NodeMessage::HardwareReport { hardware_nix }) => {
                                if hardware_nix.len() <= 131_072
                                    && !is_placeholder_or_empty_hardware(&hardware_nix)
                                    && let Ok(Some(row)) =
                                        sqlx::query("SELECT hardware_nix FROM nodes WHERE id = ?")
                                            .bind(&node_id)
                                            .fetch_optional(&state.db)
                                            .await
                                {
                                    let current: String = row.get("hardware_nix");
                                    if is_placeholder_or_empty_hardware(&current) {
                                        let _ = sqlx::query(
                                            "UPDATE nodes SET hardware_nix = ? WHERE id = ?",
                                        )
                                        .bind(&hardware_nix)
                                        .bind(&node_id)
                                        .execute(&state.db)
                                        .await;
                                        state
                                            .record_audit(
                                                &node_id,
                                                "node.hardware_captured",
                                                &node_id,
                                                "auto-captured",
                                            )
                                            .await;
                                    }
                                }
                            }
                            Ok(NodeMessage::Ping) => {
                                if send_msg(&mut ws_tx, &ServerMessage::Pong).await.is_err() {
                                    break;
                                }
                            }
                            Ok(NodeMessage::AuthResponse { .. }) => {}
                            Err(e) => warn!(%node_id, ?e, "invalid node websocket message"),
                        }
                    }
                    Some(Ok(Message::Ping(_)))
                    | Some(Ok(Message::Pong(_)))
                    | Some(Ok(Message::Binary(_))) => {
                        last_rx = tokio::time::Instant::now();
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                }
            }
        }
    }

    if remove_if_same_session(&state, &node_id, &weak_tx).await {
        let _ = sqlx::query("UPDATE nodes SET status = 'offline' WHERE id = ?")
            .bind(&node_id)
            .execute(&state.db)
            .await;
        info!(%node_id, "node disconnected");
    } else {
        info!(%node_id, "stale node websocket closed; keeping newer/deleted state");
    }
}

const MAX_PERSISTED_LOG_BYTES: i64 = 512 * 1024;

pub async fn append_generation_log(db: &sqlx::SqlitePool, job_id: &str, line: &str) {
    if job_id.is_empty() {
        return;
    }
    let chunk = format!("{line}\n");
    let _ = sqlx::query(
        "UPDATE generations
         SET build_log = CASE
             WHEN length(build_log) < ? THEN build_log || ?
             ELSE build_log
         END
         WHERE id = ?",
    )
    .bind(MAX_PERSISTED_LOG_BYTES)
    .bind(&chunk)
    .bind(job_id)
    .execute(db)
    .await;
}

async fn send_msg<S>(sink: &mut S, msg: &ServerMessage) -> Result<(), ()>
where
    S: SinkExt<Message> + Unpin,
{
    let json = serde_json::to_string(msg).map_err(|_| ())?;
    match tokio::time::timeout(WS_SEND_TIMEOUT, sink.send(Message::Text(json.into()))).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn appends_node_logs_and_caps_size() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO generations (id, target_type, target_id, policy_snapshot, build_log, created_at)
             VALUES ('g1', 'node', 'n1', '{}', 'nix build line\n', 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        append_generation_log(&db, "g1", "activating (test): /nix/store/abc").await;
        append_generation_log(&db, "g1", "rolling back to /nix/store/old").await;

        let row = sqlx::query("SELECT build_log FROM generations WHERE id = 'g1'")
            .fetch_one(&db)
            .await
            .unwrap();
        let log: String = row.get("build_log");
        assert!(log.contains("nix build line\n"));
        assert!(log.contains("activating (test): /nix/store/abc\n"));
        assert!(log.contains("rolling back to /nix/store/old\n"));

        // Verify cap stops appending once >= MAX_PERSISTED_LOG_BYTES.
        let big = "x".repeat(MAX_PERSISTED_LOG_BYTES as usize + 16);
        sqlx::query("UPDATE generations SET build_log = ? WHERE id = 'g1'")
            .bind(&big)
            .execute(&db)
            .await
            .unwrap();
        append_generation_log(&db, "g1", "should-be-dropped").await;
        let row2 = sqlx::query("SELECT build_log FROM generations WHERE id = 'g1'")
            .fetch_one(&db)
            .await
            .unwrap();
        let log2: String = row2.get("build_log");
        assert!(!log2.contains("should-be-dropped"));
    }

    #[tokio::test]
    async fn cleanup_guard_does_not_evict_reconnected_session() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let data_dir =
            std::env::temp_dir().join(format!("deskix-ws-guard-{}", uuid::Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let state = AppState::new(db, keys, data_dir.clone(), ".".into(), None);

        // Active session is removed cleanly.
        let (tx1, _rx1) = mpsc::channel::<ServerMessage>(4);
        let weak1 = tx1.downgrade();
        state.live_nodes.write().await.insert("n1".into(), tx1);
        assert!(remove_if_same_session(&state, "n1", &weak1).await);
        assert!(!state.live_nodes.read().await.contains_key("n1"));

        // Replaced session must NOT evict the newer session.
        let (tx2, _rx2) = mpsc::channel::<ServerMessage>(4);
        let weak2 = tx2.downgrade();
        state.live_nodes.write().await.insert("n1".into(), tx2);
        let (tx3, _rx3) = mpsc::channel::<ServerMessage>(4);
        let weak3 = tx3.downgrade();
        state.live_nodes.write().await.insert("n1".into(), tx3);
        assert!(!remove_if_same_session(&state, "n1", &weak2).await);
        assert!(state.live_nodes.read().await.contains_key("n1"));

        // Deleted node returns false cleanly.
        state.live_nodes.write().await.remove("n1");
        assert!(!remove_if_same_session(&state, "n1", &weak3).await);

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    fn build_masked_text_frame(payload: &[u8]) -> Vec<u8> {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x81); // FIN + text frame
        if payload.len() < 126 {
            frame.push(0x80 | payload.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        frame
    }

    async fn read_server_text_frame(stream: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncReadExt;
        let mut header = [0u8; 2];
        stream.read_exact(&mut header).await.unwrap();
        let mut len = (header[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).await.unwrap();
            len = u16::from_be_bytes(ext) as usize;
        }
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).await.unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[tokio::test]
    async fn idle_websocket_marks_node_offline() {
        use deskix_lib::crypto::{generate_keypair, sign_hex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let kp = generate_keypair().unwrap();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, status, created_at)
             VALUES ('n-idle', 'idle-host', 'default', ?, 'offline', 1)",
        )
        .bind(&kp.public_key)
        .execute(&db)
        .await
        .unwrap();

        let data_dir =
            std::env::temp_dir().join(format!("deskix-ws-idle-{}", uuid::Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let state = AppState::new(db, keys, data_dir.clone(), ".".into(), None);

        let app = axum::Router::new()
            .route(
                "/ws/node",
                axum::routing::get(|ws: WebSocketUpgrade, State(s): State<AppState>| async move {
                    ws.on_upgrade(move |sock| {
                        handle_node_socket_with_timeout(sock, s, Duration::from_millis(300))
                    })
                }),
            )
            .with_state(state.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET /ws/node HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();

        // Read HTTP 101 response headers
        let mut hdr_buf = Vec::new();
        let mut tmp = [0u8; 1];
        while !hdr_buf.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut tmp).await.unwrap();
            hdr_buf.push(tmp[0]);
        }

        // Complete Ed25519 AuthChallenge -> AuthResponse -> AuthOk
        let challenge_raw = read_server_text_frame(&mut stream).await;
        let ServerMessage::AuthChallenge { nonce } =
            serde_json::from_str(&challenge_raw).unwrap()
        else {
            panic!("expected AuthChallenge, got {challenge_raw}");
        };
        let sig = sign_hex(&kp.secret_key, nonce.as_bytes()).unwrap();
        let resp_json = serde_json::to_string(&NodeMessage::AuthResponse {
            node_id: "n-idle".into(),
            signature: sig,
        })
        .unwrap();
        stream
            .write_all(&build_masked_text_frame(resp_json.as_bytes()))
            .await
            .unwrap();
        let ok_raw = read_server_text_frame(&mut stream).await;
        assert!(ok_raw.contains("auth_ok"), "unexpected reply: {ok_raw}");

        // Verify node is online right after auth
        assert!(state.live_nodes.read().await.contains_key("n-idle"));
        let row_on = sqlx::query("SELECT status FROM nodes WHERE id = 'n-idle'")
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert_eq!(row_on.get::<String, _>("status"), "online");

        // Stay completely silent (simulating blackhole DROP firewall rule) and wait for timeout.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            if !state.live_nodes.read().await.contains_key("n-idle") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            !state.live_nodes.read().await.contains_key("n-idle"),
            "idle node should have been removed from live_nodes"
        );
        let row_off = sqlx::query("SELECT status FROM nodes WHERE id = 'n-idle'")
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert_eq!(row_off.get::<String, _>("status"), "offline");

        srv.abort();
        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[tokio::test]
    async fn merges_org_group_node_secrets_precedence() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, status, created_at)
             VALUES ('n1', 'host-1', 'default', 'pk1', 'online', 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        let data_dir =
            std::env::temp_dir().join(format!("deskix-ws-sec-{}", uuid::Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let state = AppState::new(db, keys, data_dir.clone(), ".".into(), None);

        let entries = [
            ("org", "default", "shared", "from-org"),
            ("org", "default", "only_org", "org-val"),
            ("group", "default", "shared", "from-group"),
            ("group", "default", "node_over", "group-val"),
            ("node", "n1", "node_over", "node-val"),
        ];
        for (i, (st, si, name, val)) in entries.into_iter().enumerate() {
            let (nonce, ct) = state.keys.encrypt_secret(val.as_bytes()).unwrap();
            sqlx::query(
                "INSERT INTO secrets (id, scope_type, scope_id, name, nonce_hex, ciphertext_hex, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, 1)",
            )
            .bind(format!("s{i}"))
            .bind(st)
            .bind(si)
            .bind(name)
            .bind(nonce)
            .bind(ct)
            .execute(&state.db)
            .await
            .unwrap();
        }

        let (tx, mut rx) = mpsc::channel::<ServerMessage>(4);
        state.live_nodes.write().await.insert("n1".into(), tx);
        push_secrets_to_node(&state, "n1", true).await;

        let Some(ServerMessage::SecretEnvelope { secrets, .. }) = rx.recv().await else {
            panic!("expected SecretEnvelope");
        };
        let map: BTreeMap<String, String> =
            secrets.into_iter().map(|s| (s.name, s.value)).collect();
        assert_eq!(map.get("only_org").map(String::as_str), Some("org-val"));
        assert_eq!(map.get("shared").map(String::as_str), Some("from-group"));
        assert_eq!(map.get("node_over").map(String::as_str), Some("node-val"));

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[tokio::test]
    async fn offline_revoked_node_receives_revoke_frame_on_reconnect() {
        use deskix_lib::crypto::{generate_keypair, sign_hex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let kp = generate_keypair().unwrap();
        sqlx::query(
            "INSERT INTO revoked_keys (public_key, node_id, hostname, revoked_by, reason, revoked_at)
             VALUES (?, 'n-rev', 'rev-host', 'admin', 'lost laptop', 1)",
        )
        .bind(&kp.public_key)
        .execute(&db)
        .await
        .unwrap();

        let data_dir =
            std::env::temp_dir().join(format!("deskix-ws-rev-{}", uuid::Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let state = AppState::new(db, keys, data_dir.clone(), ".".into(), None);

        let app = axum::Router::new()
            .route("/ws/node", axum::routing::get(node_ws_handler))
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET /ws/node HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut hdr_buf = Vec::new();
        let mut tmp = [0u8; 1];
        while !hdr_buf.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut tmp).await.unwrap();
            hdr_buf.push(tmp[0]);
        }

        let challenge_raw = read_server_text_frame(&mut stream).await;
        let ServerMessage::AuthChallenge { nonce } =
            serde_json::from_str(&challenge_raw).unwrap()
        else {
            panic!("expected AuthChallenge");
        };
        let sig = sign_hex(&kp.secret_key, nonce.as_bytes()).unwrap();
        let resp_json = serde_json::to_string(&NodeMessage::AuthResponse {
            node_id: "n-rev".into(),
            signature: sig,
        })
        .unwrap();
        stream
            .write_all(&build_masked_text_frame(resp_json.as_bytes()))
            .await
            .unwrap();

        let reply_raw = read_server_text_frame(&mut stream).await;
        let reply: ServerMessage = serde_json::from_str(&reply_raw).unwrap();
        match reply {
            ServerMessage::Revoke { reason } => assert_eq!(reason, "lost laptop"),
            other => panic!("expected Revoke, got {other:?}"),
        }

        srv.abort();
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
