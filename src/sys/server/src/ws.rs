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
         WHERE (scope_type = 'group' AND scope_id = ?)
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

    // Node-scoped secrets override group-scoped secrets with the same name.
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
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
        if scope_type == "node" {
            node_overrides.push((name, value));
        } else {
            merged.insert(name, value);
        }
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
    let Some(node_row) =
        sqlx::query("SELECT current_store_path, desired_store_path FROM nodes WHERE id = ?")
            .bind(node_id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
    else {
        return;
    };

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
    let cache_url = std::env::var("DESKIX_CACHE_URL")
        .unwrap_or_else(|_| "http://10.0.2.2:8080/cache".to_string());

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

pub async fn node_ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_node_socket(socket, state))
}

async fn handle_node_socket(socket: WebSocket, state: AppState) {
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
        _ => {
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
    state.live_nodes.write().await.insert(node_id.clone(), tx);

    let _ = sqlx::query("UPDATE nodes SET status = 'online', last_seen = ? WHERE id = ?")
        .bind(unix_now())
        .bind(&node_id)
        .execute(&state.db)
        .await;

    push_secrets_to_node(&state, &node_id, false).await;
    push_desired_generation_if_needed(&state, &node_id).await;

    info!(%node_id, "node connected over WebSocket");

    loop {
        tokio::select! {
            outgoing = rx.recv() => {
                match outgoing {
                    Some(msg) => {
                        if send_msg(&mut ws_tx, &msg).await.is_err() {
                            break;
                        }
                    }
                    None => break, // Channel closed (e.g. node deleted/revoked)
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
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
                                let _ = state.log_tx.send(chunk);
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
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }

    state.live_nodes.write().await.remove(&node_id);
    let _ = sqlx::query("UPDATE nodes SET status = 'offline' WHERE id = ?")
        .bind(&node_id)
        .execute(&state.db)
        .await;

    info!(%node_id, "node disconnected");
}

async fn send_msg<S>(sink: &mut S, msg: &ServerMessage) -> Result<(), ()>
where
    S: SinkExt<Message> + Unpin,
{
    let json = serde_json::to_string(msg).map_err(|_| ())?;
    sink.send(Message::Text(json.into())).await.map_err(|_| ())
}
