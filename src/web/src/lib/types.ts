export interface HealthStatus {
	status: string;
	version: string;
	protocol_version: number;
}

export interface HardwareSummary {
	arch: string;
	cpu_model: string;
	cpu_cores: number;
	total_ram_mb: number;
	os_version: string;
}

export interface NodeTelemetry {
	cpu_percent: number;
	ram_used_mb: number;
	ram_total_mb: number;
	disk_used_gb: number;
	disk_total_gb: number;
	uptime_secs: number;
	active_generation: string;
}

export interface FirewallPolicy {
	enable?: boolean;
	allowedTCPPorts: number[];
	allowedUDPPorts: number[];
}

export interface NetworkPolicy {
	firewall?: FirewallPolicy;
}

export interface SshPolicy {
	enable?: boolean;
	passwordAuthentication?: boolean;
}

export interface StabilityPolicy {
	gcOlderThan?: string;
	configurationLimit?: number;
}

export interface GpuPolicy {
	driver?: string;
	cuda: boolean;
}

export interface Policy {
	hostname?: string;
	apps?: string[];
	flatpaks?: string[];
	network?: NetworkPolicy;
	ssh?: SshPolicy;
	stability?: StabilityPolicy;
	gpu?: GpuPolicy;
}

export interface NodeView {
	id: string;
	hostname: string;
	group_id: string;
	public_key: string;
	hardware: HardwareSummary;
	current_store_path: string;
	desired_store_path: string;
	status: string;
	last_seen: number | null;
	telemetry: NodeTelemetry;
}

export interface NodeDetailView extends NodeView {
	policy: Policy;
	custom_nix: string;
	hardware_nix: string;
}

export interface PendingBindingView {
	id: string;
	bind_code: string;
	hostname: string;
	public_key: string;
	hardware: HardwareSummary;
	expires_at: number;
	created_at: number;
}

export interface GroupView {
	id: string;
	name: string;
	policy: Policy;
	custom_nix: string;
	channel: string;
	created_at: number;
}

export interface EvalDiffView {
	target_type: string;
	target_id: string;
	hostname: string;
	apps: string[];
	tcp_ports: number[];
	udp_ports: number[];
	ssh_enabled: boolean;
	gc_options: string;
	configuration_limit: number;
	errors: string[];
	warnings: string[];
}

export interface GenerationView {
	id: string;
	target_type: string;
	target_id: string;
	label: string;
	policy_snapshot: string;
	custom_nix_snapshot: string;
	store_path: string;
	closure_signature: string;
	status: string;
	error_message: string;
	build_log: string;
	created_at: number;
	finished_at: number | null;
}

export interface SecretMetaView {
	id: string;
	scope_type: string;
	scope_id: string;
	name: string;
	updated_at: number;
}

export interface AuditLogView {
	id: string;
	actor: string;
	action: string;
	target: string;
	details: string;
	created_at: number;
}

export interface OrgSettingsView {
	name: string;
	policy: Policy;
	custom_nix: string;
	channel: string;
	updated_at: number;
}

export interface RevokedKeyView {
	public_key: string;
	node_id: string;
	hostname: string;
	revoked_by: string;
	reason: string;
	revoked_at: number;
}

export interface SigningKeysView {
	org_signing_pub: string;
	cache_pub: string;
}

export interface AuthStatus {
	setup_required: boolean;
	authenticated: boolean;
	username: string | null;
}

export interface LogChunk {
	job_id: string;
	stream: string;
	line: string;
}

export interface PackageSearchItem {
	name: string;
	source: 'nixpkgs' | 'flatpak';
	version: string;
	description: string;
}

export interface DeployResult {
	generation_id: string;
	store_path: string;
	notified_nodes: number;
}

export interface RollbackResult {
	generation_id: string;
	store_path: string;
	notified_nodes: number;
}
