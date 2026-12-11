mod routes;
mod state;
mod ws;

use axum::{
    Router,
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
};
use rust_embed::Embed;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use state::AppState;
use std::net::SocketAddr;
use tracing::info;

#[derive(Embed)]
#[folder = "../../web/build/"]
struct WebAssets;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("deskix_server=debug,tower_http=info")
        .init();

    let db_path = std::env::var("DESKIX_DB").unwrap_or_else(|_| "deskix.db".to_string());
    let listen_addr: SocketAddr = std::env::var("DESKIX_LISTEN")
        .unwrap_or_else(|_| "0.0.0.0:8080".to_string())
        .parse()
        .expect("invalid DESKIX_LISTEN address");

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

    let state = AppState::new(db);

    let app = Router::new()
        .route("/api/health", get(routes::health_handler))
        .route("/api/bind", post(routes::create_bind))
        .route("/api/bind/{id}", get(routes::poll_bind))
        .route("/api/bindings", get(routes::list_bindings))
        .route("/api/bindings/{id}/approve", post(routes::approve_binding))
        .route("/api/bindings/{id}/reject", post(routes::reject_binding))
        .route("/api/nodes", get(routes::list_nodes))
        .route("/api/nodes/{id}", delete(routes::delete_node))
        .route("/api/groups", get(routes::list_groups))
        .route("/ws/node", get(ws::node_ws_handler))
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

    if path.starts_with("api/") || path.starts_with("ws/") {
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
