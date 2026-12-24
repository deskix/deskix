use crate::keys::ServerKeys;
use deskix_lib::{LogChunk, PackageSearchItem, ServerMessage};
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{OnceCell, RwLock, broadcast, mpsc};
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub live_nodes: Arc<RwLock<HashMap<String, mpsc::Sender<ServerMessage>>>>,
    pub keys: Arc<ServerKeys>,
    pub cache_index: Arc<RwLock<HashMap<String, PathBuf>>>,
    pub data_dir: PathBuf,
    pub repo_dir: PathBuf,
    pub log_tx: broadcast::Sender<LogChunk>,
    pub admin_cache_token: Option<String>,
    pub http_client: reqwest::Client,
    pub nix_search_aliases: Arc<RwLock<HashMap<String, String>>>,
    pub pkg_search_cache: Arc<RwLock<HashMap<String, Vec<PackageSearchItem>>>>,
    pub nixpkgs_ref: Arc<OnceCell<String>>,
    pub login_failures: Arc<RwLock<HashMap<String, Vec<i64>>>>,
}

impl AppState {
    pub fn new(
        db: SqlitePool,
        keys: ServerKeys,
        data_dir: PathBuf,
        repo_dir: PathBuf,
        admin_cache_token: Option<String>,
    ) -> Self {
        let (log_tx, _) = broadcast::channel(256);
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent(concat!("deskix/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            db,
            live_nodes: Arc::new(RwLock::new(HashMap::new())),
            keys: Arc::new(keys),
            cache_index: Arc::new(RwLock::new(HashMap::new())),
            data_dir,
            repo_dir,
            log_tx,
            admin_cache_token,
            http_client,
            nix_search_aliases: Arc::new(RwLock::new(HashMap::new())),
            pkg_search_cache: Arc::new(RwLock::new(HashMap::new())),
            nixpkgs_ref: Arc::new(OnceCell::new()),
            login_failures: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn record_audit(&self, actor: &str, action: &str, target: &str, details: &str) {
        let id = Uuid::new_v4().to_string();
        let _ = sqlx::query(
            "INSERT INTO audit_logs (id, actor, action, target, details, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(details)
        .bind(unix_now())
        .execute(&self.db)
        .await;
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
