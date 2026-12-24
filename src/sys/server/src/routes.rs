use crate::auth::AuthUser;
use crate::builder::{
    DraftOverride, dispatch_deploy, eval_target, is_placeholder_or_empty_hardware, load_and_stage,
    spawn_build, validate_channel, validate_group_channel,
};
use crate::cache::index_closure;
use crate::packages::search_packages as run_package_search;
use crate::state::{AppState, unix_now};
use crate::ws::{push_secrets_for_scope, push_secrets_to_node};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use deskix_lib::{
    ApproveBindRequest, AuditLogView, BindPollResponse, BindRequest, BindResponse, BindStatus,
    BuildRequest, CreateGroupRequest, DeployGenerationRequest, EvalDiffView, EvalRequest,
    GenerationView, GroupView, HardwareSummary, HealthStatus, NodeDetailView, NodeTelemetry,
    NodeView, OrgSettingsView, PROTOCOL_VERSION, PackageSearchItem, PendingBindingView, Policy,
    RevokedKeyView, SecretMetaView, ServerMessage, SetSecretRequest, SigningKeysView,
    UpdateGroupPolicyRequest, UpdateNodePolicyRequest, UpdateOrgSettingsRequest,
    crypto::{generate_bind_code, generate_nonce_hex},
};
use serde::Deserialize;
use sqlx::Row;
use tracing::error;
use uuid::Uuid;

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        error!(?err, "database error");
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal database error".into(),
        )
    }
}

#[derive(Deserialize, Default)]
pub struct TargetQuery {
    pub target_type: Option<String>,
    pub target_id: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct ScopeQuery {
    pub scope_type: Option<String>,
    pub scope_id: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct RollbackNodeRequest {
    #[serde(default)]
    pub generation_id: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct DeleteNodeQuery {
    pub reason: Option<String>,
    pub keep_revoked: Option<bool>,
}

#[derive(Deserialize, Default)]
pub struct PackageSearchQuery {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub channel: Option<String>,
}

pub async fn search_packages(
    State(state): State<AppState>,
    Query(query): Query<PackageSearchQuery>,
) -> Json<Vec<PackageSearchItem>> {
    let q = query.q.unwrap_or_default();
    let kind = query.kind.unwrap_or_else(|| "all".to_string());
    let channel = match query.channel.filter(|c| !c.trim().is_empty()) {
        Some(c) => Some(c),
        None => sqlx::query("SELECT channel FROM org_settings WHERE id = 'default'")
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<String, _>("channel"))
            .filter(|c| !c.trim().is_empty()),
    };
    Json(run_package_search(&state, &q, &kind, channel.as_deref()).await)
}

pub async fn validate_canary_nodes(
    db: &sqlx::SqlitePool,
    target_type: &str,
    target_id: &str,
    ids: &[String],
) -> Result<Vec<String>, ApiError> {
    let mut unique = Vec::new();
    for raw in ids {
        let id = raw.trim();
        if id.is_empty() || unique.iter().any(|existing: &String| existing == id) {
            continue;
        }
        unique.push(id.to_string());
    }
    if unique.is_empty() {
        return Ok(unique);
    }

    match target_type {
        "node" => {
            for nid in &unique {
                if nid != target_id {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        format!("canary node '{nid}' does not match target node '{target_id}'"),
                    ));
                }
            }
        }
        "group" => {
            for nid in &unique {
                let exists = sqlx::query("SELECT 1 FROM nodes WHERE id = ? AND group_id = ?")
                    .bind(nid)
                    .bind(target_id)
                    .fetch_optional(db)
                    .await?;
                if exists.is_none() {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        format!("node '{nid}' is not a member of group '{target_id}'"),
                    ));
                }
            }
        }
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "target_type must be 'group' or 'node'".into(),
            ));
        }
    }
    Ok(unique)
}

pub async fn health_handler() -> Json<HealthStatus> {
    Json(HealthStatus {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
    })
}

pub async fn get_keys(State(state): State<AppState>) -> Json<SigningKeysView> {
    Json(SigningKeysView {
        org_signing_pub: state.keys.org_signing.public_key.clone(),
        cache_pub: state.keys.cache_pub.clone(),
    })
}

pub async fn validate_deploy_hardware(
    db: &sqlx::SqlitePool,
    target_type: &str,
    target_id: &str,
    only_node_ids: Option<&[String]>,
) -> Result<(), ApiError> {
    match target_type {
        "node" => {
            let row = sqlx::query("SELECT hostname, hardware_nix FROM nodes WHERE id = ?")
                .bind(target_id)
                .fetch_optional(db)
                .await?
                .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "node not found".into()))?;
            let hostname: String = row.get("hostname");
            let hw: String = row.get("hardware_nix");
            if is_placeholder_or_empty_hardware(&hw) {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    format!(
                        "cannot deploy to node '{hostname}': hardware.nix is missing or still placeholder"
                    ),
                ));
            }
            Ok(())
        }
        "group" => {
            let rows = if let Some(ids) = only_node_ids
                && !ids.is_empty()
            {
                let mut collected = Vec::new();
                for nid in ids {
                    if let Some(r) = sqlx::query(
                        "SELECT id, hostname, hardware_nix FROM nodes WHERE id = ? AND group_id = ?",
                    )
                    .bind(nid)
                    .bind(target_id)
                    .fetch_optional(db)
                    .await?
                    {
                        collected.push(r);
                    }
                }
                collected
            } else {
                sqlx::query("SELECT id, hostname, hardware_nix FROM nodes WHERE group_id = ?")
                    .bind(target_id)
                    .fetch_all(db)
                    .await?
            };

            let mut missing_hosts: Vec<String> = Vec::new();
            let mut distinct_hw: Vec<String> = Vec::new();
            for row in rows {
                let host: String = row.get("hostname");
                let hw: String = row.get("hardware_nix");
                if is_placeholder_or_empty_hardware(&hw) {
                    missing_hosts.push(host);
                } else {
                    let t = hw.trim();
                    if !distinct_hw.iter().any(|existing| existing == t) {
                        distinct_hw.push(t.to_string());
                    }
                }
            }
            if !missing_hosts.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    format!(
                        "cannot deploy: hardware.nix is missing or still placeholder on {}",
                        missing_hosts.join(", ")
                    ),
                ));
            }
            if distinct_hw.len() > 1 {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "cannot deploy shared group closure to heterogeneous hardware; deploy per-node"
                        .into(),
                ));
            }
            Ok(())
        }
        _ => Err(ApiError(
            StatusCode::BAD_REQUEST,
            "target_type must be 'group' or 'node'".into(),
        )),
    }
}

pub async fn create_bind(
    State(state): State<AppState>,
    Json(req): Json<BindRequest>,
) -> Result<(StatusCode, Json<BindResponse>), ApiError> {
    if req.hardware_nix.len() > 131_072 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "hardware_nix exceeds 128 KiB limit".into(),
        ));
    }

    let revoked = sqlx::query("SELECT reason FROM revoked_keys WHERE public_key = ?")
        .bind(&req.public_key)
        .fetch_optional(&state.db)
        .await?;
    if revoked.is_some() {
        state
            .record_audit(&req.hostname, "node.bind_blocked", &req.public_key, "revoked key")
            .await;
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "node key is revoked; allow re-bind in Audit -> Revoked Keys".into(),
        ));
    }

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
        "INSERT INTO bindings (id, bind_code, hostname, public_key, hardware_json, hardware_nix, status, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
    )
    .bind(&binding_id)
    .bind(&bind_code)
    .bind(&req.hostname)
    .bind(&req.public_key)
    .bind(&hw_json)
    .bind(&req.hardware_nix)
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
    let mut signing_pub = None;
    let mut cache_pub = None;
    let mut cache_token = None;

    if status == BindStatus::Bound
        && let Some(ref node_id) = assigned_node_id
        && let Some(node_row) = sqlx::query("SELECT group_id, cache_token FROM nodes WHERE id = ?")
            .bind(node_id)
            .fetch_optional(&state.db)
            .await?
    {
        group_id = Some(node_row.get("group_id"));
        let tok: String = node_row.get("cache_token");
        if !tok.is_empty() {
            cache_token = Some(tok);
        }
        signing_pub = Some(state.keys.org_signing.public_key.clone());
        cache_pub = Some(state.keys.cache_pub.clone());
    }

    Ok(Json(BindPollResponse {
        status,
        node_id: assigned_node_id,
        group_id,
        signing_pub,
        cache_pub,
        cache_token,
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
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    body: Option<Json<ApproveBindRequest>>,
) -> Result<Json<NodeView>, ApiError> {
    let group_id = body
        .and_then(|Json(b)| b.group_id)
        .unwrap_or_else(|| "default".to_string());

    let mut tx = state.db.begin().await?;

    let group_exists = sqlx::query("SELECT 1 FROM groups WHERE id = ?")
        .bind(&group_id)
        .fetch_optional(&mut *tx)
        .await?;
    if group_exists.is_none() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("group not found: {group_id}"),
        ));
    }

    let row = sqlx::query(
        "SELECT hostname, public_key, hardware_json, hardware_nix, status, expires_at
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
    let hardware_nix: String = row.get("hardware_nix");

    let revoked = sqlx::query("SELECT 1 FROM revoked_keys WHERE public_key = ?")
        .bind(&public_key)
        .fetch_optional(&mut *tx)
        .await?;
    if revoked.is_some() {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "node key is revoked; allow re-bind in Audit -> Revoked Keys".into(),
        ));
    }

    let node_id = Uuid::new_v4().to_string();
    let cache_token = generate_nonce_hex()
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    sqlx::query(
        "INSERT INTO nodes (id, hostname, group_id, public_key, hardware_json, hardware_nix, cache_token, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, 'offline', ?)",
    )
    .bind(&node_id)
    .bind(&hostname)
    .bind(&group_id)
    .bind(&public_key)
    .bind(&hardware_json)
    .bind(&hardware_nix)
    .bind(&cache_token)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE bindings SET status = 'bound', assigned_node_id = ? WHERE id = ?")
        .bind(&node_id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    state
        .record_audit(&user.username, "node.bind_approve", &node_id, &hostname)
        .await;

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
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let res =
        sqlx::query("UPDATE bindings SET status = 'rejected' WHERE id = ? AND status = 'pending'")
            .bind(&id)
            .execute(&state.db)
            .await?;

    if res.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "pending binding not found".into(),
        ));
    }
    state
        .record_audit(&user.username, "node.bind_reject", &id, "")
        .await;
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

pub async fn get_node(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NodeDetailView>, ApiError> {
    let row = sqlx::query(
        "SELECT id, hostname, group_id, public_key, hardware_json, current_store_path, desired_store_path, last_seen, telemetry_json, policy_json, custom_nix, hardware_nix
         FROM nodes WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "node not found".into()))?;

    let live = state.live_nodes.read().await;
    let hw_str: String = row.get("hardware_json");
    let tel_str: String = row.get("telemetry_json");
    let pol_str: String = row.get("policy_json");
    let status = if live.contains_key(&id) {
        "online"
    } else {
        "offline"
    };

    Ok(Json(NodeDetailView {
        node: NodeView {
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
        },
        policy: serde_json::from_str(&pol_str).unwrap_or_default(),
        custom_nix: row.get("custom_nix"),
        hardware_nix: row.get("hardware_nix"),
    }))
}

pub async fn update_node_policy(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(req): Json<UpdateNodePolicyRequest>,
) -> Result<StatusCode, ApiError> {
    let policy_json = serde_json::to_string(&req.policy)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;

    let existing =
        sqlx::query("SELECT group_id, custom_nix, hardware_nix FROM nodes WHERE id = ?")
            .bind(&id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "node not found".into()))?;

    let old_group_id: String = existing.get("group_id");
    let group_id = match req.group_id {
        Some(ref gid) => {
            let trimmed = gid.trim().to_string();
            let exists = sqlx::query("SELECT 1 FROM groups WHERE id = ?")
                .bind(&trimmed)
                .fetch_optional(&state.db)
                .await?;
            if exists.is_none() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    format!("group not found: {trimmed}"),
                ));
            }
            trimmed
        }
        None => old_group_id.clone(),
    };

    let custom_nix = req
        .custom_nix
        .unwrap_or_else(|| existing.get("custom_nix"));
    let hardware_nix = req
        .hardware_nix
        .unwrap_or_else(|| existing.get("hardware_nix"));

    sqlx::query(
        "UPDATE nodes SET group_id = ?, policy_json = ?, custom_nix = ?, hardware_nix = ? WHERE id = ?",
    )
    .bind(&group_id)
    .bind(&policy_json)
    .bind(&custom_nix)
    .bind(&hardware_nix)
    .bind(&id)
    .execute(&state.db)
    .await?;

    if group_id != old_group_id {
        push_secrets_to_node(&state, &id, true).await;
    }

    let details = if group_id != old_group_id {
        format!("group={old_group_id}->{group_id}")
    } else {
        String::new()
    };
    state
        .record_audit(&user.username, "node.policy_update", &id, &details)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn rollback_node(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(node_id): Path<String>,
    body: Option<Json<RollbackNodeRequest>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let node_row = sqlx::query("SELECT group_id, current_store_path FROM nodes WHERE id = ?")
        .bind(&node_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "node not found".into()))?;

    let group_id: String = node_row.get("group_id");
    let current_store_path: String = node_row.get("current_store_path");
    let requested_gen = body.and_then(|Json(b)| b.generation_id);

    let gen_row = if let Some(ref gen_id) = requested_gen {
        sqlx::query(
            "SELECT id, store_path, closure_signature, status
             FROM generations
             WHERE id = ?
               AND ((target_type = 'node' AND target_id = ?)
                    OR (target_type = 'group' AND target_id = ?))
               AND status IN ('ready', 'deployed', 'rolled_back')
               AND store_path != ''
               AND closure_signature != ''",
        )
        .bind(gen_id)
        .bind(&node_id)
        .bind(&group_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| {
            ApiError(
                StatusCode::NOT_FOUND,
                "rollback target generation not found or not deployable for this node".into(),
            )
        })?
    } else {
        sqlx::query(
            "SELECT id, store_path, closure_signature, status
             FROM generations
             WHERE ((target_type = 'node' AND target_id = ?)
                    OR (target_type = 'group' AND target_id = ?))
               AND status IN ('deployed', 'ready')
               AND store_path != ''
               AND store_path != ?
               AND closure_signature != ''
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(&node_id)
        .bind(&group_id)
        .bind(&current_store_path)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| {
            ApiError(
                StatusCode::NOT_FOUND,
                "no previous deployable generation found for this node".into(),
            )
        })?
    };

    let gen_id: String = gen_row.get("id");
    let store_path: String = gen_row.get("store_path");
    let closure_signature: String = gen_row.get("closure_signature");

    index_closure(&state, &store_path)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let notified = dispatch_deploy(
        &state,
        &gen_id,
        "node",
        &node_id,
        &store_path,
        &closure_signature,
        None,
    )
    .await;

    state
        .record_audit(
            &user.username,
            "node.rollback_trigger",
            &node_id,
            &format!("{gen_id} -> {store_path}"),
        )
        .await;

    Ok(Json(serde_json::json!({
        "generation_id": gen_id,
        "store_path": store_path,
        "notified_nodes": notified,
    })))
}

pub async fn delete_node(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Query(q): Query<DeleteNodeQuery>,
) -> Result<StatusCode, ApiError> {
    let keep_revoked = q.keep_revoked.unwrap_or(true);
    let reason = q
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("revoked by admin")
        .to_string();

    let node_row = sqlx::query("SELECT hostname, public_key FROM nodes WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "node not found".into()))?;
    let hostname: String = node_row.get("hostname");
    let public_key: String = node_row.get("public_key");

    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM bindings WHERE assigned_node_id = ? OR public_key = ?")
        .bind(&id)
        .bind(&public_key)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM secrets WHERE scope_type = 'node' AND scope_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM nodes WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    if keep_revoked {
        sqlx::query(
            "INSERT OR REPLACE INTO revoked_keys (public_key, node_id, hostname, revoked_by, reason, revoked_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&public_key)
        .bind(&id)
        .bind(&hostname)
        .bind(&user.username)
        .bind(&reason)
        .bind(unix_now())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    // Send revoke directive before closing the live WebSocket sender so dnode wipes secrets and stops reconnecting.
    let live_tx = state.live_nodes.write().await.remove(&id);
    if let Some(tx) = live_tx {
        let _ = tx
            .send(ServerMessage::Revoke {
                reason: reason.clone(),
            })
            .await;
    }

    state
        .record_audit(
            &user.username,
            "node.revoke",
            &id,
            &format!("{hostname}: {reason}"),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_revoked_keys(
    State(state): State<AppState>,
) -> Result<Json<Vec<RevokedKeyView>>, ApiError> {
    let rows = sqlx::query(
        "SELECT public_key, node_id, hostname, revoked_by, reason, revoked_at
         FROM revoked_keys ORDER BY revoked_at DESC",
    )
    .fetch_all(&state.db)
    .await?;

    let list = rows
        .into_iter()
        .map(|row| RevokedKeyView {
            public_key: row.get("public_key"),
            node_id: row.get("node_id"),
            hostname: row.get("hostname"),
            revoked_by: row.get("revoked_by"),
            reason: row.get("reason"),
            revoked_at: row.get("revoked_at"),
        })
        .collect();
    Ok(Json(list))
}

pub async fn unrevoke_key(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(public_key): Path<String>,
) -> Result<StatusCode, ApiError> {
    let key = public_key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid public key".into(),
        ));
    }

    let res = sqlx::query("DELETE FROM revoked_keys WHERE public_key = ?")
        .bind(key)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "revoked key not found".into(),
        ));
    }

    state
        .record_audit(&user.username, "node.key_unrevoke", key, "")
        .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_org(State(state): State<AppState>) -> Result<Json<OrgSettingsView>, ApiError> {
    let row = sqlx::query(
        "SELECT name, policy_json, custom_nix, channel, updated_at
         FROM org_settings WHERE id = 'default'",
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(row) = row {
        let p_str: String = row.get("policy_json");
        let policy: Policy = serde_json::from_str(&p_str).unwrap_or_default();
        Ok(Json(OrgSettingsView {
            name: row.get("name"),
            policy,
            custom_nix: row.get("custom_nix"),
            channel: row.get("channel"),
            updated_at: row.get("updated_at"),
        }))
    } else {
        Ok(Json(OrgSettingsView {
            name: "Organization".into(),
            policy: Policy::default(),
            custom_nix: String::new(),
            channel: "nixos-26.05".into(),
            updated_at: 0,
        }))
    }
}

pub async fn update_org(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<UpdateOrgSettingsRequest>,
) -> Result<StatusCode, ApiError> {
    let policy_json = serde_json::to_string(&req.policy)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;

    let existing = sqlx::query(
        "SELECT name, custom_nix, channel FROM org_settings WHERE id = 'default'",
    )
    .fetch_optional(&state.db)
    .await?;

    let name = match req.name {
        Some(n) => {
            let t = n.trim().to_string();
            if t.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "org name cannot be empty".into(),
                ));
            }
            t
        }
        None => existing
            .as_ref()
            .map(|r| r.get::<String, _>("name"))
            .unwrap_or_else(|| "Organization".into()),
    };

    let custom_nix = req.custom_nix.unwrap_or_else(|| {
        existing
            .as_ref()
            .map(|r| r.get::<String, _>("custom_nix"))
            .unwrap_or_default()
    });

    let channel = match req.channel {
        Some(c) => validate_channel(&c).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?,
        None => existing
            .as_ref()
            .map(|r| r.get::<String, _>("channel"))
            .unwrap_or_else(|| "nixos-26.05".into()),
    };

    let now = unix_now();
    sqlx::query(
        "INSERT INTO org_settings (id, name, policy_json, custom_nix, channel, updated_at)
         VALUES ('default', ?, ?, ?, ?, ?)
         ON CONFLICT (id)
         DO UPDATE SET name = excluded.name,
                       policy_json = excluded.policy_json,
                       custom_nix = excluded.custom_nix,
                       channel = excluded.channel,
                       updated_at = excluded.updated_at",
    )
    .bind(&name)
    .bind(&policy_json)
    .bind(&custom_nix)
    .bind(&channel)
    .bind(now)
    .execute(&state.db)
    .await?;

    state
        .record_audit(
            &user.username,
            "org.settings_update",
            "default",
            &format!("name={name}, channel={channel}"),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_groups(State(state): State<AppState>) -> Result<Json<Vec<GroupView>>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, name, policy_json, custom_nix, channel, created_at FROM groups ORDER BY created_at ASC",
    )
    .fetch_all(&state.db)
    .await?;

    let groups = rows
        .into_iter()
        .map(|row| {
            let p_str: String = row.get("policy_json");
            let policy: Policy = serde_json::from_str(&p_str).unwrap_or_default();
            GroupView {
                id: row.get("id"),
                name: row.get("name"),
                policy,
                custom_nix: row.get("custom_nix"),
                channel: row.get("channel"),
                created_at: row.get("created_at"),
            }
        })
        .collect();

    Ok(Json(groups))
}

pub async fn get_group(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<GroupView>, ApiError> {
    let row = sqlx::query(
        "SELECT id, name, policy_json, custom_nix, channel, created_at FROM groups WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "group not found".into()))?;

    let p_str: String = row.get("policy_json");
    let policy: Policy = serde_json::from_str(&p_str).unwrap_or_default();
    Ok(Json(GroupView {
        id: row.get("id"),
        name: row.get("name"),
        policy,
        custom_nix: row.get("custom_nix"),
        channel: row.get("channel"),
        created_at: row.get("created_at"),
    }))
}

pub async fn create_group(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateGroupRequest>,
) -> Result<(StatusCode, Json<GroupView>), ApiError> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "group name cannot be empty".into(),
        ));
    }
    let channel = validate_group_channel(req.channel.as_deref().unwrap_or(""))
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;

    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let id = if slug.is_empty() {
        Uuid::new_v4().to_string()
    } else {
        let taken = sqlx::query("SELECT 1 FROM groups WHERE id = ?")
            .bind(&slug)
            .fetch_optional(&state.db)
            .await?;
        if taken.is_some() {
            Uuid::new_v4().to_string()
        } else {
            slug
        }
    };

    let dup_name = sqlx::query("SELECT 1 FROM groups WHERE name = ?")
        .bind(&name)
        .fetch_optional(&state.db)
        .await?;
    if dup_name.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("group '{name}' already exists"),
        ));
    }

    let now = unix_now();
    sqlx::query(
        "INSERT INTO groups (id, name, policy_json, custom_nix, channel, created_at)
         VALUES (?, ?, '{}', '', ?, ?)",
    )
    .bind(&id)
    .bind(&name)
    .bind(&channel)
    .bind(now)
    .execute(&state.db)
    .await?;

    state
        .record_audit(&user.username, "group.create", &id, &format!("name={name}, channel={channel}"))
        .await;

    Ok((
        StatusCode::CREATED,
        Json(GroupView {
            id,
            name,
            policy: Policy::default(),
            custom_nix: String::new(),
            channel,
            created_at: now,
        }),
    ))
}

pub async fn update_group_policy(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(req): Json<UpdateGroupPolicyRequest>,
) -> Result<StatusCode, ApiError> {
    let policy_json = serde_json::to_string(&req.policy)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;

    let existing = sqlx::query("SELECT custom_nix, channel FROM groups WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "group not found".into()))?;

    let custom_nix = req
        .custom_nix
        .unwrap_or_else(|| existing.get("custom_nix"));
    let channel = match req.channel {
        Some(c) => validate_group_channel(&c).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?,
        None => existing.get("channel"),
    };

    sqlx::query("UPDATE groups SET policy_json = ?, custom_nix = ?, channel = ? WHERE id = ?")
        .bind(&policy_json)
        .bind(&custom_nix)
        .bind(&channel)
        .bind(&id)
        .execute(&state.db)
        .await?;

    state
        .record_audit(&user.username, "group.policy_update", &id, &format!("channel={channel}"))
        .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn eval_policy(
    State(state): State<AppState>,
    Json(req): Json<EvalRequest>,
) -> Result<Json<EvalDiffView>, ApiError> {
    let has_draft = req.policy.is_some()
        || req.custom_nix.is_some()
        || req.hardware_nix.is_some()
        || req.channel.is_some();
    let draft = if has_draft {
        Some(DraftOverride {
            policy: req.policy,
            custom_nix: req.custom_nix,
            hardware_nix: req.hardware_nix,
            channel: req.channel,
        })
    } else {
        None
    };
    let diff = eval_target(&state, &req.target_type, &req.target_id, draft.as_ref())
        .await
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(diff))
}

pub async fn create_build(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<BuildRequest>,
) -> Result<(StatusCode, Json<GenerationView>), ApiError> {
    let canary_ids = match req.canary_node_ids {
        Some(ref ids) => {
            let validated =
                validate_canary_nodes(&state.db, &req.target_type, &req.target_id, ids).await?;
            if validated.is_empty() {
                None
            } else {
                Some(validated)
            }
        }
        None => None,
    };

    let deploy = req.deploy.unwrap_or(false);
    if deploy {
        validate_deploy_hardware(&state.db, &req.target_type, &req.target_id, canary_ids.as_deref())
            .await?;
    }

    let id = Uuid::new_v4().to_string();
    let staged = load_and_stage(
        &state,
        &req.target_type,
        &req.target_id,
        &format!("build-{id}"),
    )
    .await
    .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;

    let label = req.label.unwrap_or_default();
    let now = unix_now();

    sqlx::query(
        "INSERT INTO generations (id, target_type, target_id, label, policy_snapshot, custom_nix_snapshot, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'building', ?)",
    )
    .bind(&id)
    .bind(&req.target_type)
    .bind(&req.target_id)
    .bind(&label)
    .bind(&staged.policy_json)
    .bind(&staged.custom_nix)
    .bind(now)
    .execute(&state.db)
    .await?;

    let audit_detail = if let Some(ref c) = canary_ids {
        format!("{}:{} (canary={})", req.target_type, req.target_id, c.len())
    } else {
        format!("{}:{}", req.target_type, req.target_id)
    };
    state
        .record_audit(&user.username, "generation.build_start", &id, &audit_detail)
        .await;

    let view = GenerationView {
        id: id.clone(),
        target_type: req.target_type.clone(),
        target_id: req.target_id.clone(),
        label,
        policy_snapshot: staged.policy_json.clone(),
        custom_nix_snapshot: staged.custom_nix.clone(),
        store_path: String::new(),
        closure_signature: String::new(),
        status: "building".into(),
        error_message: String::new(),
        build_log: String::new(),
        created_at: now,
        finished_at: None,
    };

    spawn_build(
        state,
        id,
        req.target_type,
        req.target_id,
        staged,
        deploy,
        canary_ids,
    );
    Ok((StatusCode::ACCEPTED, Json(view)))
}

fn row_to_generation(row: sqlx::sqlite::SqliteRow) -> GenerationView {
    GenerationView {
        id: row.get("id"),
        target_type: row.get("target_type"),
        target_id: row.get("target_id"),
        label: row.get("label"),
        policy_snapshot: row.get("policy_snapshot"),
        custom_nix_snapshot: row.get("custom_nix_snapshot"),
        store_path: row.get("store_path"),
        closure_signature: row.get("closure_signature"),
        status: row.get("status"),
        error_message: row.get("error_message"),
        build_log: row.get("build_log"),
        created_at: row.get("created_at"),
        finished_at: row.get("finished_at"),
    }
}

pub async fn list_generations(
    State(state): State<AppState>,
    Query(q): Query<TargetQuery>,
) -> Result<Json<Vec<GenerationView>>, ApiError> {
    let rows = match (q.target_type, q.target_id) {
        (Some(tt), Some(ti)) => {
            sqlx::query(
                "SELECT id, target_type, target_id, label, policy_snapshot, custom_nix_snapshot, store_path, closure_signature, status, error_message, build_log, created_at, finished_at
                 FROM generations WHERE target_type = ? AND target_id = ? ORDER BY created_at DESC LIMIT 100",
            )
            .bind(tt)
            .bind(ti)
            .fetch_all(&state.db)
            .await?
        }
        _ => {
            sqlx::query(
                "SELECT id, target_type, target_id, label, policy_snapshot, custom_nix_snapshot, store_path, closure_signature, status, error_message, build_log, created_at, finished_at
                 FROM generations ORDER BY created_at DESC LIMIT 100",
            )
            .fetch_all(&state.db)
            .await?
        }
    };

    Ok(Json(rows.into_iter().map(row_to_generation).collect()))
}

pub async fn get_generation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<GenerationView>, ApiError> {
    let row = sqlx::query(
        "SELECT id, target_type, target_id, label, policy_snapshot, custom_nix_snapshot, store_path, closure_signature, status, error_message, build_log, created_at, finished_at
         FROM generations WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "generation not found".into()))?;

    Ok(Json(row_to_generation(row)))
}

pub async fn deploy_generation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    body: Option<Json<DeployGenerationRequest>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let row = sqlx::query(
        "SELECT target_type, target_id, store_path, closure_signature, status
         FROM generations WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "generation not found".into()))?;

    let target_type: String = row.get("target_type");
    let target_id: String = row.get("target_id");
    let store_path: String = row.get("store_path");
    let closure_signature: String = row.get("closure_signature");
    let status: String = row.get("status");

    if !matches!(status.as_str(), "ready" | "deployed" | "rolled_back")
        || store_path.is_empty()
        || closure_signature.is_empty()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("generation is not deployable (status={status})"),
        ));
    }

    let canary_ids = match body.and_then(|Json(b)| b.node_ids) {
        Some(ref ids) => {
            let validated =
                validate_canary_nodes(&state.db, &target_type, &target_id, ids).await?;
            if validated.is_empty() {
                None
            } else {
                Some(validated)
            }
        }
        None => None,
    };

    validate_deploy_hardware(&state.db, &target_type, &target_id, canary_ids.as_deref()).await?;

    index_closure(&state, &store_path)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let notified = dispatch_deploy(
        &state,
        &id,
        &target_type,
        &target_id,
        &store_path,
        &closure_signature,
        canary_ids.as_deref(),
    )
    .await;

    let audit_detail = if let Some(ref c) = canary_ids {
        format!("{target_type}:{target_id} (canary={}) -> {store_path}", c.len())
    } else {
        format!("{target_type}:{target_id} -> {store_path}")
    };
    state
        .record_audit(&user.username, "generation.deploy", &id, &audit_detail)
        .await;

    Ok(Json(serde_json::json!({
        "generation_id": id,
        "store_path": store_path,
        "notified_nodes": notified,
    })))
}

pub async fn list_secrets(
    State(state): State<AppState>,
    Query(q): Query<ScopeQuery>,
) -> Result<Json<Vec<SecretMetaView>>, ApiError> {
    let rows = match (q.scope_type, q.scope_id) {
        (Some(st), Some(si)) => {
            sqlx::query(
                "SELECT id, scope_type, scope_id, name, updated_at
                 FROM secrets WHERE scope_type = ? AND scope_id = ? ORDER BY name ASC",
            )
            .bind(st)
            .bind(si)
            .fetch_all(&state.db)
            .await?
        }
        _ => {
            sqlx::query(
                "SELECT id, scope_type, scope_id, name, updated_at
                 FROM secrets ORDER BY scope_type, scope_id, name ASC",
            )
            .fetch_all(&state.db)
            .await?
        }
    };

    let list = rows
        .into_iter()
        .map(|row| SecretMetaView {
            id: row.get("id"),
            scope_type: row.get("scope_type"),
            scope_id: row.get("scope_id"),
            name: row.get("name"),
            updated_at: row.get("updated_at"),
        })
        .collect();
    Ok(Json(list))
}

pub async fn set_secret(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<SetSecretRequest>,
) -> Result<Json<SecretMetaView>, ApiError> {
    if !matches!(req.scope_type.as_str(), "org" | "group" | "node") {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "scope_type must be 'org', 'group', or 'node'".into(),
        ));
    }
    if req.name.trim().is_empty()
        || !req
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid secret name".into(),
        ));
    }

    if req.scope_type == "org" {
        if req.scope_id != "default" {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "org scope_id must be 'default'".into(),
            ));
        }
    } else if req.scope_type == "group" {
        let exists = sqlx::query("SELECT 1 FROM groups WHERE id = ?")
            .bind(&req.scope_id)
            .fetch_optional(&state.db)
            .await?;
        if exists.is_none() {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                format!("group not found: {}", req.scope_id),
            ));
        }
    } else {
        let exists = sqlx::query("SELECT 1 FROM nodes WHERE id = ?")
            .bind(&req.scope_id)
            .fetch_optional(&state.db)
            .await?;
        if exists.is_none() {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                format!("node not found: {}", req.scope_id),
            ));
        }
    }

    let (nonce_hex, ciphertext_hex) = state
        .keys
        .encrypt_secret(req.value.as_bytes())
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now = unix_now();
    let new_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO secrets (id, scope_type, scope_id, name, nonce_hex, ciphertext_hex, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (scope_type, scope_id, name)
         DO UPDATE SET nonce_hex = excluded.nonce_hex,
                       ciphertext_hex = excluded.ciphertext_hex,
                       updated_at = excluded.updated_at",
    )
    .bind(&new_id)
    .bind(&req.scope_type)
    .bind(&req.scope_id)
    .bind(&req.name)
    .bind(&nonce_hex)
    .bind(&ciphertext_hex)
    .bind(now)
    .execute(&state.db)
    .await?;

    let row = sqlx::query(
        "SELECT id, updated_at FROM secrets WHERE scope_type = ? AND scope_id = ? AND name = ?",
    )
    .bind(&req.scope_type)
    .bind(&req.scope_id)
    .bind(&req.name)
    .fetch_one(&state.db)
    .await?;
    let id: String = row.get("id");
    let updated_at: i64 = row.get("updated_at");

    // Log name and scope only, never secret contents.
    state
        .record_audit(
            &user.username,
            "secret.set",
            &format!("{}:{}", req.scope_type, req.scope_id),
            &req.name,
        )
        .await;

    push_secrets_for_scope(&state, &req.scope_type, &req.scope_id).await;

    Ok(Json(SecretMetaView {
        id,
        scope_type: req.scope_type,
        scope_id: req.scope_id,
        name: req.name,
        updated_at,
    }))
}

pub async fn delete_secret(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let row = sqlx::query("SELECT scope_type, scope_id, name FROM secrets WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "secret not found".into()))?;

    let scope_type: String = row.get("scope_type");
    let scope_id: String = row.get("scope_id");
    let name: String = row.get("name");

    sqlx::query("DELETE FROM secrets WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;

    push_secrets_for_scope(&state, &scope_type, &scope_id).await;

    state
        .record_audit(&user.username, "secret.delete", &format!("{scope_type}:{scope_id}"), &name)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
) -> Result<Json<Vec<AuditLogView>>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, actor, action, target, details, created_at
         FROM audit_logs ORDER BY created_at DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;

    let list = rows
        .into_iter()
        .map(|row| AuditLogView {
            id: row.get("id"),
            actor: row.get("actor"),
            action: row.get("action"),
            target: row.get("target"),
            details: row.get("details"),
            created_at: row.get("created_at"),
        })
        .collect();
    Ok(Json(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn validates_canary_nodes_membership() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query("INSERT INTO groups (id, name, created_at) VALUES ('gpu', 'GPU', 1)")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, status, created_at)
             VALUES ('n1', 'h1', 'default', 'pk1', 'offline', 1),
                    ('n2', 'h2', 'gpu', 'pk2', 'offline', 1)",
        )
        .execute(&db)
        .await
        .unwrap();

        let ok = validate_canary_nodes(&db, "group", "default", &["n1".into(), "n1".into()])
            .await
            .unwrap();
        assert_eq!(ok, vec!["n1"]);

        assert!(validate_canary_nodes(&db, "group", "default", &["n2".into()]).await.is_err());
        assert!(validate_canary_nodes(&db, "group", "default", &["missing".into()]).await.is_err());
        assert!(validate_canary_nodes(&db, "node", "n1", &["n2".into()]).await.is_err());
        assert_eq!(
            validate_canary_nodes(&db, "node", "n1", &["n1".into()]).await.unwrap(),
            vec!["n1"]
        );
    }

    #[tokio::test]
    async fn validates_deploy_hardware_guardrails() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        sqlx::query("INSERT INTO groups (id, name, created_at) VALUES ('same', 'Same', 1), ('mixed', 'Mixed', 2)")
            .execute(&db)
            .await
            .unwrap();

        let hw_a = "{ modulesPath, ... }: { imports = [ (modulesPath + \"/virtualisation/qemu-vm.nix\") ]; boot.loader.grub.enable = false; }";
        let hw_b = "{ ... }: { fileSystems.\"/\" = { device = \"/dev/nvme0n1p2\"; fsType = \"ext4\"; }; }";
        let hw_ph = "{ ... }: { fileSystems.\"/\" = { device = \"/dev/null\"; fsType = \"ext4\"; }; }";

        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, hardware_nix, status, created_at)
             VALUES ('empty', 'empty-host', 'default', 'pk1', '', 'offline', 1),
                    ('ph', 'ph-host', 'default', 'pk2', ?, 'offline', 1),
                    ('s1', 's1-host', 'same', 'pk3', ?, 'offline', 1),
                    ('s2', 's2-host', 'same', 'pk4', ?, 'offline', 1),
                    ('m1', 'm1-host', 'mixed', 'pk5', ?, 'offline', 1),
                    ('m2', 'm2-host', 'mixed', 'pk6', ?, 'offline', 1)",
        )
        .bind(hw_ph)
        .bind(hw_a)
        .bind(hw_a)
        .bind(hw_a)
        .bind(hw_b)
        .execute(&db)
        .await
        .unwrap();

        // Empty and placeholder single nodes are rejected.
        assert!(validate_deploy_hardware(&db, "node", "empty", None).await.is_err());
        assert!(validate_deploy_hardware(&db, "node", "ph", None).await.is_err());
        // Valid single node is allowed.
        assert!(validate_deploy_hardware(&db, "node", "s1", None).await.is_ok());

        // Group with missing/placeholder nodes is rejected.
        assert!(validate_deploy_hardware(&db, "group", "default", None).await.is_err());
        // Homogeneous group is allowed.
        assert!(validate_deploy_hardware(&db, "group", "same", None).await.is_ok());
        // Heterogeneous group is rejected for full deploy, allowed for single canary.
        assert!(validate_deploy_hardware(&db, "group", "mixed", None).await.is_err());
        assert!(validate_deploy_hardware(&db, "group", "mixed", Some(&["m1".into()])).await.is_ok());
    }

    async fn test_state() -> (AppState, std::path::PathBuf) {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let data_dir =
            std::env::temp_dir().join(format!("deskix-routes-test-{}", Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        (AppState::new(db, keys, data_dir.clone(), ".".into(), None), data_dir)
    }

    fn test_admin() -> AuthUser {
        AuthUser {
            id: "u1".into(),
            username: "admin".into(),
        }
    }

    #[tokio::test]
    async fn revoking_node_cleans_secrets_blocks_rebind_and_unrevoke_allows() {
        let (state, data_dir) = test_state().await;
        let pub_key = "aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";
        sqlx::query(
            "INSERT INTO nodes (id, hostname, group_id, public_key, status, created_at)
             VALUES ('n-rev', 'laptop-rev', 'default', ?, 'online', 1)",
        )
        .bind(pub_key)
        .execute(&state.db)
        .await
        .unwrap();
        let (nonce, ct) = state.keys.encrypt_secret(b"topsecret").unwrap();
        sqlx::query(
            "INSERT INTO secrets (id, scope_type, scope_id, name, nonce_hex, ciphertext_hex, updated_at)
             VALUES ('sec1', 'node', 'n-rev', 'vpn_key', ?, ?, 1)",
        )
        .bind(nonce)
        .bind(ct)
        .execute(&state.db)
        .await
        .unwrap();

        let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerMessage>(4);
        state.live_nodes.write().await.insert("n-rev".into(), tx);

        let status = delete_node(
            State(state.clone()),
            Extension(test_admin()),
            Path("n-rev".into()),
            Query(DeleteNodeQuery {
                reason: Some("decommissioned".into()),
                keep_revoked: Some(true),
            }),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::NO_CONTENT);

        // Live node received Revoke message before channel drop.
        match rx.recv().await {
            Some(ServerMessage::Revoke { reason }) => assert_eq!(reason, "decommissioned"),
            other => panic!("expected Revoke, got {other:?}"),
        }

        // Node-scoped secrets deleted.
        let sec_left = sqlx::query("SELECT 1 FROM secrets WHERE scope_type = 'node' AND scope_id = 'n-rev'")
            .fetch_optional(&state.db)
            .await
            .unwrap();
        assert!(sec_left.is_none());

        // Re-bind with revoked key is rejected with 403 Forbidden.
        let bind_err = create_bind(
            State(state.clone()),
            Json(BindRequest {
                hostname: "laptop-rev".into(),
                public_key: pub_key.into(),
                hardware: HardwareSummary::default(),
                hardware_nix: String::new(),
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(bind_err.0, StatusCode::FORBIDDEN);

        // Unrevoke allows re-bind.
        let unrev = unrevoke_key(
            State(state.clone()),
            Extension(test_admin()),
            Path(pub_key.into()),
        )
        .await
        .unwrap();
        assert_eq!(unrev, StatusCode::NO_CONTENT);

        let (bind_status, _) = create_bind(
            State(state.clone()),
            Json(BindRequest {
                hostname: "laptop-rev".into(),
                public_key: pub_key.into(),
                hardware: HardwareSummary::default(),
                hardware_nix: String::new(),
            }),
        )
        .await
        .unwrap();
        assert_eq!(bind_status, StatusCode::CREATED);

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[tokio::test]
    async fn org_settings_get_update_and_org_secret_scope() {
        let (state, data_dir) = test_state().await;

        let status = update_org(
            State(state.clone()),
            Extension(test_admin()),
            Json(UpdateOrgSettingsRequest {
                name: Some("Acme Corp".into()),
                policy: Policy {
                    apps: vec!["curl".into()],
                    ..Default::default()
                },
                custom_nix: Some("{ ... }: { time.timeZone = \"UTC\"; }".into()),
                channel: Some("stable".into()),
            }),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::NO_CONTENT);

        let Json(org) = get_org(State(state.clone())).await.unwrap();
        assert_eq!(org.name, "Acme Corp");
        assert_eq!(org.policy.apps, vec!["curl"]);
        assert_eq!(org.channel, "nixos-26.05");
        assert!(org.custom_nix.contains("timeZone"));

        let Json(sec) = set_secret(
            State(state.clone()),
            Extension(test_admin()),
            Json(SetSecretRequest {
                scope_type: "org".into(),
                scope_id: "default".into(),
                name: "wifi_psk".into(),
                value: "secret-psk".into(),
            }),
        )
        .await
        .unwrap();
        assert_eq!(sec.scope_type, "org");
        assert_eq!(sec.scope_id, "default");

        let bad = set_secret(
            State(state.clone()),
            Extension(test_admin()),
            Json(SetSecretRequest {
                scope_type: "org".into(),
                scope_id: "other".into(),
                name: "wifi_psk".into(),
                value: "secret-psk".into(),
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(bad.0, StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
