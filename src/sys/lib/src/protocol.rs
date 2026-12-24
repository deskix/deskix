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
    #[serde(default)]
    pub hardware_nix: String,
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
    #[serde(default)]
    pub signing_pub: Option<String>,
    #[serde(default)]
    pub cache_pub: Option<String>,
    #[serde(default)]
    pub cache_token: Option<String>,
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

// Structured policy matching deskix-policy.json consumed by src/nix/module.nix
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Policy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flatpaks: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh: Option<SshPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stability: Option<StabilityPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firewall: Option<FirewallPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct FirewallPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable: Option<bool>,
    #[serde(rename = "allowedTCPPorts", default)]
    pub allowed_tcp_ports: Vec<u16>,
    #[serde(rename = "allowedUDPPorts", default)]
    pub allowed_udp_ports: Vec<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct SshPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_authentication: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct StabilityPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gc_older_than: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration_limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct GpuPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    pub cuda: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SecretItem {
    pub name: String,
    pub value: String,
}

impl std::fmt::Debug for SecretItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretItem")
            .field("name", &self.name)
            .field("value", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogChunk {
    pub job_id: String,
    pub stream: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    AuthChallenge {
        nonce: String,
    },
    AuthOk {
        node_id: String,
        #[serde(default)]
        signing_pub: Option<String>,
        #[serde(default)]
        cache_pub: Option<String>,
    },
    AuthError {
        reason: String,
    },
    DeployCommand {
        generation_id: String,
        store_path: String,
        signature: String,
        reboot_required: bool,
        cache_url: String,
    },
    SecretEnvelope {
        scope_type: String,
        scope_id: String,
        secrets: Vec<SecretItem>,
    },
    LogChunk(LogChunk),
    Revoke {
        reason: String,
    },
    Pong,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeMessage {
    AuthResponse {
        node_id: String,
        signature: String,
    },
    Heartbeat(NodeTelemetry),
    HealthAck {
        generation_id: String,
        store_path: String,
    },
    RollbackAlert {
        generation_id: String,
        failed_store_path: String,
        reverted_store_path: String,
        reason: String,
    },
    LogChunk(LogChunk),
    HardwareReport {
        hardware_nix: String,
    },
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
pub struct NodeDetailView {
    #[serde(flatten)]
    pub node: NodeView,
    pub policy: Policy,
    pub custom_nix: String,
    pub hardware_nix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupView {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub policy: Policy,
    #[serde(default)]
    pub custom_nix: String,
    #[serde(default)]
    pub channel: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
    #[serde(default)]
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateGroupPolicyRequest {
    pub policy: Policy,
    #[serde(default)]
    pub custom_nix: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateNodePolicyRequest {
    pub policy: Policy,
    #[serde(default)]
    pub custom_nix: Option<String>,
    #[serde(default)]
    pub hardware_nix: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalRequest {
    pub target_type: String,
    pub target_id: String,
    #[serde(default)]
    pub policy: Option<Policy>,
    #[serde(default)]
    pub custom_nix: Option<String>,
    #[serde(default)]
    pub hardware_nix: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EvalDiffView {
    pub target_type: String,
    pub target_id: String,
    pub hostname: String,
    pub apps: Vec<String>,
    pub tcp_ports: Vec<u16>,
    pub udp_ports: Vec<u16>,
    pub ssh_enabled: bool,
    pub gc_options: String,
    pub configuration_limit: u32,
    pub errors: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRequest {
    pub target_type: String,
    pub target_id: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub deploy: Option<bool>,
    #[serde(default)]
    pub canary_node_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeployGenerationRequest {
    #[serde(default)]
    pub node_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageSearchItem {
    pub name: String,
    pub source: String,
    pub version: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationView {
    pub id: String,
    pub target_type: String,
    pub target_id: String,
    pub label: String,
    pub policy_snapshot: String,
    pub custom_nix_snapshot: String,
    pub store_path: String,
    pub closure_signature: String,
    pub status: String,
    pub error_message: String,
    pub build_log: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSecretRequest {
    pub scope_type: String,
    pub scope_id: String,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretMetaView {
    pub id: String,
    pub scope_type: String,
    pub scope_id: String,
    pub name: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogView {
    pub id: String,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub details: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgSettingsView {
    pub name: String,
    #[serde(default)]
    pub policy: Policy,
    #[serde(default)]
    pub custom_nix: String,
    #[serde(default)]
    pub channel: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateOrgSettingsRequest {
    #[serde(default)]
    pub name: Option<String>,
    pub policy: Policy,
    #[serde(default)]
    pub custom_nix: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevokedKeyView {
    pub public_key: String,
    pub node_id: String,
    pub hostname: String,
    pub revoked_by: String,
    pub reason: String,
    pub revoked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SigningKeysView {
    pub org_signing_pub: String,
    pub cache_pub: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthStatusView {
    pub setup_required: bool,
    pub authenticated: bool,
    pub username: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthCredentialsRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}
