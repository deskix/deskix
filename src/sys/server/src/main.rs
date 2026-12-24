mod auth;
mod builder;
mod cache;
mod keys;
mod packages;
mod routes;
mod state;
mod ws;

use axum::{
    Router,
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post, put},
};
use keys::ServerKeys;
use rust_embed::Embed;
use sqlx::{
    Row,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use state::AppState;
use std::{net::SocketAddr, path::PathBuf};
use tracing::{info, warn};

#[derive(Embed)]
#[folder = "../../web/build/"]
struct WebAssets;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dserver=info,tower_http=info".into()),
        )
        .init();

    let db_path = std::env::var("DESKIX_DB").unwrap_or_else(|_| "deskix.db".to_string());
    let data_dir =
        PathBuf::from(std::env::var("DESKIX_DATA_DIR").unwrap_or_else(|_| "deskix-data".into()));
    let repo_dir = PathBuf::from(std::env::var("DESKIX_REPO_DIR").unwrap_or_else(|_| ".".into()));
    let admin_cache_token = std::env::var("DESKIX_CACHE_TOKEN").ok();
    let listen_addr: SocketAddr = std::env::var("DESKIX_LISTEN")
        .unwrap_or_else(|_| "0.0.0.0:8080".to_string())
        .parse()
        .expect("invalid DESKIX_LISTEN address");

    let keys = ServerKeys::load_or_create(&data_dir).expect("failed to load/create server keys");

    let connect_opts = SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);

    let db = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_opts)
        .await
        .expect("failed to connect to sqlite");

    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("failed to run database migrations");

    // Clean stale online flags if the server restarted
    sqlx::query("UPDATE nodes SET status = 'offline'")
        .execute(&db)
        .await
        .expect("failed to reset node online statuses");

    // Mark any in-flight builds interrupted by restart as failed
    sqlx::query(
        "UPDATE generations
         SET status = 'failed', error_message = 'interrupted by server restart', finished_at = ?
         WHERE status = 'building'",
    )
    .bind(state::unix_now())
    .execute(&db)
    .await
    .expect("failed to clean interrupted builds");

    auth::prune_expired_sessions(&db).await;
    auth::seed_admin_from_env(&db).await;

    let state = AppState::new(db, keys, data_dir, repo_dir, admin_cache_token);

    // Re-index existing ready/deployed closures into the binary cache map.
    if let Ok(rows) = sqlx::query(
        "SELECT DISTINCT store_path FROM generations
         WHERE status IN ('ready', 'deployed') AND store_path != ''",
    )
    .fetch_all(&state.db)
    .await
    {
        for row in rows {
            let store_path: String = row.get("store_path");
            if let Err(e) = cache::index_closure(&state, &store_path).await {
                warn!(%store_path, %e, "skipping missing closure during cache index");
            }
        }
    }

    let admin_routes = Router::new()
        .route("/api/auth/logout-all", post(auth::logout_all))
        .route("/api/auth/password", post(auth::change_password))
        .route("/api/org", get(routes::get_org).put(routes::update_org))
        .route("/api/revoked-keys", get(routes::list_revoked_keys))
        .route("/api/revoked-keys/{public_key}", delete(routes::unrevoke_key))
        .route("/api/keys", get(routes::get_keys))
        .route("/api/bindings", get(routes::list_bindings))
        .route("/api/bindings/{id}/approve", post(routes::approve_binding))
        .route("/api/bindings/{id}/reject", post(routes::reject_binding))
        .route("/api/nodes", get(routes::list_nodes))
        .route("/api/nodes/{id}", get(routes::get_node).delete(routes::delete_node))
        .route("/api/nodes/{id}/policy", put(routes::update_node_policy))
        .route("/api/nodes/{id}/rollback", post(routes::rollback_node))
        .route("/api/groups", get(routes::list_groups).post(routes::create_group))
        .route("/api/groups/{id}", get(routes::get_group))
        .route("/api/groups/{id}/policy", put(routes::update_group_policy))
        .route("/api/eval", post(routes::eval_policy))
        .route("/api/packages/search", get(routes::search_packages))
        .route("/api/builds", post(routes::create_build))
        .route("/api/generations", get(routes::list_generations))
        .route("/api/generations/{id}", get(routes::get_generation))
        .route("/api/generations/{id}/deploy", post(routes::deploy_generation))
        .route("/api/secrets", get(routes::list_secrets).put(routes::set_secret))
        .route("/api/secrets/{id}", delete(routes::delete_secret))
        .route("/api/audit", get(routes::list_audit_logs))
        .route("/ws/logs", get(ws::logs_ws_handler))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth::require_admin,
        ));

    let app = Router::new()
        .route("/api/health", get(routes::health_handler))
        .route("/api/auth/status", get(auth::auth_status))
        .route("/api/auth/setup", post(auth::setup_admin))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/bind", post(routes::create_bind))
        .route("/api/bind/{id}", get(routes::poll_bind))
        .route("/cache/nix-cache-info", get(cache::nix_cache_info))
        .route("/cache/nar/{file}", get(cache::serve_nar))
        .route("/cache/{file}", get(cache::serve_narinfo))
        .route("/ws/node", get(ws::node_ws_handler))
        .merge(admin_routes)
        .fallback(static_handler)
        .with_state(state);

    info!(%db_path, "dserver listening on http://{listen_addr}");

    let listener = tokio::net::TcpListener::bind(listen_addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .await
        .expect("server error");
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    if path.starts_with("api/") || path.starts_with("ws/") || path.starts_with("cache/") {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    }

    if !path.is_empty()
        && let Some(asset) = WebAssets::get(path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return ([(header::CONTENT_TYPE, mime.as_ref())], asset.data).into_response();
    }

    match WebAssets::get("index.html") {
        Some(index) => Html(index.data).into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Frontend build missing. Run `npm run build` inside src/web/.",
        )
            .into_response(),
    }
}
