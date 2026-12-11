use crate::state::{AppState, unix_now};
use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
};
use deskix_lib::{
    NodeMessage, ServerMessage,
    crypto::{generate_nonce_hex, verify_hex},
};
use futures_util::{SinkExt, StreamExt};
use sqlx::Row;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, warn};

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
        let _ = send_msg(&mut ws_tx, &ServerMessage::AuthError {
            reason: "expected auth_response".into(),
        })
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
            let _ = send_msg(&mut ws_tx, &ServerMessage::AuthError {
                reason: "unknown or unbound node".into(),
            })
            .await;
            return;
        }
    };

    let public_key: String = row.get("public_key");
    if verify_hex(&public_key, nonce.as_bytes(), &signature).is_err() {
        warn!(%node_id, "node failed Ed25519 signature check");
        let _ = send_msg(&mut ws_tx, &ServerMessage::AuthError {
            reason: "invalid signature".into(),
        })
        .await;
        return;
    }

    if send_msg(&mut ws_tx, &ServerMessage::AuthOk {
        node_id: node_id.clone(),
    })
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
