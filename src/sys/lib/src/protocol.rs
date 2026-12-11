use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStatus {
    pub status: String,
    pub version: String,
    pub protocol_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HardwareSummary {
    pub arch: String,
    pub cpu_model: String,
    pub cpu_cores: u32,
    pub total_ram_mb: u64,
    pub os_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindRequest {
    pub hostname: String,
    pub public_key: String,
    pub hardware: HardwareSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindResponse {
    pub binding_id: String,
    pub bind_code: String,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BindStatus {
    Pending,
    Bound,
    Rejected,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindPollResponse {
    pub status: BindStatus,
    pub node_id: Option<String>,
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NodeTelemetry {
    pub cpu_percent: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub uptime_secs: u64,
    pub active_generation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    AuthChallenge { nonce: String },
    AuthOk { node_id: String },
    AuthError { reason: String },
    Pong,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeMessage {
    AuthResponse { node_id: String, signature: String },
    Heartbeat(NodeTelemetry),
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingBindingView {
    pub id: String,
    pub bind_code: String,
    pub hostname: String,
    pub public_key: String,
    pub hardware: HardwareSummary,
    pub expires_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApproveBindRequest {
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeView {
    pub id: String,
    pub hostname: String,
    pub group_id: String,
    pub public_key: String,
    pub hardware: HardwareSummary,
    pub current_store_path: String,
    pub desired_store_path: String,
    pub status: String,
    pub last_seen: Option<i64>,
    pub telemetry: NodeTelemetry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupView {
    pub id: String,
    pub name: String,
    pub created_at: i64,
}
