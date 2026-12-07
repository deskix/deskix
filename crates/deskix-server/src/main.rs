use axum::{
    Json, Router,
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use deskix_core::{HealthStatus, PROTOCOL_VERSION};
use rust_embed::Embed;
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

    let app = Router::new()
        .route("/api/health", get(health_handler))
        .fallback(static_handler);

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    info!("deskix-server listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .await
        .expect("server error");
}

async fn health_handler() -> Json<HealthStatus> {
    Json(HealthStatus {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: PROTOCOL_VERSION,
    })
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    // Never fall back to index.html for unknown /api routes
    if path.starts_with("api/") {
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
            "Frontend build missing. Run `npm run build` inside web/.",
        )
            .into_response(),
    }
}
