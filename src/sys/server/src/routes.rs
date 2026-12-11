use crate::state::{AppState, unix_now};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use deskix_lib::{
    ApproveBindRequest, BindPollResponse, BindRequest, BindResponse, BindStatus, GroupView,
    HardwareSummary, HealthStatus, NodeTelemetry, NodeView, PROTOCOL_VERSION, PendingBindingView,
    crypto::generate_bind_code,
};
use sqlx::Row;
use tracing::error;
use uuid::Uuid;

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        error!(?err, "database error");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "internal database error".into())
    }
}

pub async fn health_handler() -> Json<HealthStatus> {
    Json(HealthStatus {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
    })
}

pub async fn create_bind(
    State(state): State<AppState>,
    Json(req): Json<BindRequest>,
) -> Result<(StatusCode, Json<BindResponse>), ApiError> {
    let existing_node = sqlx::query("SELECT id FROM nodes WHERE public_key = ?")
        .bind(&req.public_key)
        .fetch_optional(&state.db)
        .await?;

    if existing_node.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "this node key is already bound to the server".into(),
        ));
    }

    let now = unix_now();
    let ttl_secs: u64 = 600;

    // Return existing active pending binding if the same key retries
    if let Some(row) = sqlx::query(
        "SELECT id, bind_code, expires_at FROM bindings WHERE public_key = ? AND status = 'pending'",
    )
    .bind(&req.public_key)
    .fetch_optional(&state.db)
    .await?
    {
        let expires_at: i64 = row.get("expires_at");
        if expires_at > now {
            return Ok((
                StatusCode::OK,
                Json(BindResponse {
                    binding_id: row.get("id"),
                    bind_code: row.get("bind_code"),
                    expires_in_secs: (expires_at - now) as u64,
                }),
            ));
        }
    }

    // Clear stale binding rows for this public key
    sqlx::query("DELETE FROM bindings WHERE public_key = ?")
        .bind(&req.public_key)
        .execute(&state.db)
        .await?;

    let binding_id = Uuid::new_v4().to_string();
    let bind_code = generate_bind_code()
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let hw_json = serde_json::to_string(&req.hardware).unwrap_or_else(|_| "{}".into());
    let expires_at = now + ttl_secs as i64;

    sqlx::query(
        "INSERT INTO bindings (id, bind_code, hostname, public_key, hardware_json, status, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, 'pending', ?, ?)",
    )
    .bind(&binding_id)
    .bind(&bind_code)
    .bind(&req.hostname)
    .bind(&req.public_key)
    .bind(&hw_json)
    .bind(expires_at)
    .bind(now)
    .execute(&state.db)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(BindResponse {
            binding_id,
            bind_code,
            expires_in_secs: ttl_secs,
        }),
    ))
}

pub async fn poll_bind(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<BindPollResponse>, ApiError> {
    let row = sqlx::query(
        "SELECT status, assigned_node_id, expires_at FROM bindings WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "binding not found".into()))?;

    let status_str: String = row.get("status");
    let assigned_node_id: Option<String> = row.get("assigned_node_id");
    let expires_at: i64 = row.get("expires_at");
    let now = unix_now();

    let status = match status_str.as_str() {
        "bound" => BindStatus::Bound,
        "rejected" => BindStatus::Rejected,
        "pending" if expires_at < now => BindStatus::Expired,
        "pending" => BindStatus::Pending,
        _ => BindStatus::Expired,
    };

    let mut group_id = None;
    if status == BindStatus::Bound
        && let Some(ref node_id) = assigned_node_id
        && let Some(node_row) = sqlx::query("SELECT group_id FROM nodes WHERE id = ?")
            .bind(node_id)
            .fetch_optional(&state.db)
            .await?
    {
        group_id = Some(node_row.get("group_id"));
    }

    Ok(Json(BindPollResponse {
        status,
        node_id: assigned_node_id,
        group_id,
    }))
}

pub async fn list_bindings(
    State(state): State<AppState>,
) -> Result<Json<Vec<PendingBindingView>>, ApiError> {
    let now = unix_now();
    let rows = sqlx::query(
        "SELECT id, bind_code, hostname, public_key, hardware_json, expires_at, created_at
         FROM bindings
         WHERE status = 'pending' AND expires_at >= ?
         ORDER BY created_at DESC",
    )
    .bind(now)
    .fetch_all(&state.db)
    .await?;

    let list = rows
        .into_iter()
        .map(|row| {
            let hw_str: String = row.get("hardware_json");
            let hardware: HardwareSummary = serde_json::from_str(&hw_str).unwrap_or_default();
            PendingBindingView {
                id: row.get("id"),
                bind_code: row.get("bind_code"),
                hostname: row.get("hostname"),
                public_key: row.get("public_key"),
                hardware,
                expires_at: row.get("expires_at"),
                created_at: row.get("created_at"),
            }
        })
        .collect();

    Ok(Json(list))
}

pub async fn approve_binding(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<ApproveBindRequest>>,
) -> Result<Json<NodeView>, ApiError> {
    let group_id = body
        .and_then(|Json(b)| b.group_id)
        .unwrap_or_else(|| "default".to_string());

    let mut tx = state.db.begin().await?;

    let row = sqlx::query(
        "SELECT hostname, public_key, hardware_json, status, expires_at
         FROM bindings WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "binding not found".into()))?;

    let status: String = row.get("status");
    let expires_at: i64 = row.get("expires_at");
    let now = unix_now();

    if status != "pending" {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("binding is already {status}"),
        ));
    }
    if expires_at < now {
        return Err(ApiError(StatusCode::GONE, "binding request expired".into()));
    }

    let hostname: String = row.get("hostname");
    let public_key: String = row.get("public_key");
    let hardware_json: String = row.get("hardware_json");
    let node_id = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO nodes (id, hostname, group_id, public_key, hardware_json, status, created_at)
         VALUES (?, ?, ?, ?, ?, 'offline', ?)",
    )
    .bind(&node_id)
    .bind(&hostname)
    .bind(&group_id)
    .bind(&public_key)
    .bind(&hardware_json)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE bindings SET status = 'bound', assigned_node_id = ? WHERE id = ?")
        .bind(&node_id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    let hardware: HardwareSummary = serde_json::from_str(&hardware_json).unwrap_or_default();

    Ok(Json(NodeView {
        id: node_id,
        hostname,
        group_id,
        public_key,
        hardware,
        current_store_path: String::new(),
        desired_store_path: String::new(),
        status: "offline".into(),
        last_seen: None,
        telemetry: NodeTelemetry::default(),
    }))
}

pub async fn reject_binding(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let res = sqlx::query("UPDATE bindings SET status = 'rejected' WHERE id = ? AND status = 'pending'")
        .bind(&id)
        .execute(&state.db)
        .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "pending binding not found".into(),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_nodes(State(state): State<AppState>) -> Result<Json<Vec<NodeView>>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, hostname, group_id, public_key, hardware_json, current_store_path, desired_store_path, last_seen, telemetry_json
         FROM nodes
         ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await?;

    let live = state.live_nodes.read().await;

    let nodes = rows
        .into_iter()
        .map(|row| {
            let id: String = row.get("id");
            let hw_str: String = row.get("hardware_json");
            let tel_str: String = row.get("telemetry_json");
            let status = if live.contains_key(&id) {
                "online"
            } else {
                "offline"
            };

            NodeView {
                id,
                hostname: row.get("hostname"),
                group_id: row.get("group_id"),
                public_key: row.get("public_key"),
                hardware: serde_json::from_str(&hw_str).unwrap_or_default(),
                current_store_path: row.get("current_store_path"),
                desired_store_path: row.get("desired_store_path"),
                status: status.to_string(),
                last_seen: row.get("last_seen"),
                telemetry: serde_json::from_str(&tel_str).unwrap_or_default(),
            }
        })
        .collect();

    Ok(Json(nodes))
}

pub async fn delete_node(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    sqlx::query("DELETE FROM bindings WHERE assigned_node_id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;

    let res = sqlx::query("DELETE FROM nodes WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "node not found".into()));
    }

    // Dropping the mpsc::Sender immediately disconnects the live WebSocket loop
    state.live_nodes.write().await.remove(&id);

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_groups(State(state): State<AppState>) -> Result<Json<Vec<GroupView>>, ApiError> {
    let rows = sqlx::query("SELECT id, name, created_at FROM groups ORDER BY created_at ASC")
        .fetch_all(&state.db)
        .await?;

    let groups = rows
        .into_iter()
        .map(|row| GroupView {
            id: row.get("id"),
            name: row.get("name"),
            created_at: row.get("created_at"),
        })
        .collect();

    Ok(Json(groups))
}
