use deskix_lib::ServerMessage;
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::{RwLock, mpsc};

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub live_nodes: Arc<RwLock<HashMap<String, mpsc::Sender<ServerMessage>>>>,
}

impl AppState {
    pub fn new(db: SqlitePool) -> Self {
        Self {
            db,
            live_nodes: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
