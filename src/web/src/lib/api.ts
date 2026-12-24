import type {
	AuditLogView,
	AuthStatus,
	DeployResult,
	EvalDiffView,
	GenerationView,
	GroupView,
	HealthStatus,
	NodeDetailView,
	NodeView,
	OrgSettingsView,
	PackageSearchItem,
	PendingBindingView,
	Policy,
	RevokedKeyView,
	RollbackResult,
	SecretMetaView,
	SigningKeysView
} from './types.js';

let unauthorizedHandler: (() => void) | null = null;

export function onUnauthorized(cb: (() => void) | null): void {
	unauthorizedHandler = cb;
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
	const headers = new Headers(init?.headers);
	if (init?.body && !headers.has('Content-Type')) {
		headers.set('Content-Type', 'application/json');
	}
	const res = await fetch(path, { ...init, headers, credentials: 'same-origin' });
	if (!res.ok) {
		if (res.status === 401 && !path.startsWith('/api/auth/')) {
			unauthorizedHandler?.();
		}
		const payload = await res.json().catch(() => null);
		const msg =
			payload && typeof payload.error === 'string'
				? payload.error
				: `HTTP ${res.status}`;
		throw new Error(msg);
	}
	if (res.status === 204) {
		return undefined as T;
	}
	return (await res.json()) as T;
}

export function buildWsUrl(path: string): string {
	const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
	return `${proto}//${window.location.host}${path}`;
}

export function getHealth(): Promise<HealthStatus> {
	return request<HealthStatus>('/api/health');
}

export function getAuthStatus(): Promise<AuthStatus> {
	return request<AuthStatus>('/api/auth/status');
}

export function setupAdmin(username: string, password: string): Promise<AuthStatus> {
	return request<AuthStatus>('/api/auth/setup', {
		method: 'POST',
		body: JSON.stringify({ username, password })
	});
}

export function login(username: string, password: string): Promise<AuthStatus> {
	return request<AuthStatus>('/api/auth/login', {
		method: 'POST',
		body: JSON.stringify({ username, password })
	});
}

export function logout(): Promise<void> {
	return request<void>('/api/auth/logout', { method: 'POST' });
}

export function logoutAll(): Promise<void> {
	return request<void>('/api/auth/logout-all', { method: 'POST' });
}

export function changePassword(currentPassword: string, newPassword: string): Promise<void> {
	return request<void>('/api/auth/password', {
		method: 'POST',
		body: JSON.stringify({
			current_password: currentPassword,
			new_password: newPassword
		})
	});
}

export function getOrg(): Promise<OrgSettingsView> {
	return request<OrgSettingsView>('/api/org');
}

export function updateOrg(payload: {
	name?: string;
	policy: Policy;
	custom_nix?: string;
	channel?: string;
}): Promise<void> {
	return request<void>('/api/org', {
		method: 'PUT',
		body: JSON.stringify(payload)
	});
}

export function listRevokedKeys(): Promise<RevokedKeyView[]> {
	return request<RevokedKeyView[]>('/api/revoked-keys');
}

export function unrevokeKey(publicKey: string): Promise<void> {
	return request<void>(`/api/revoked-keys/${encodeURIComponent(publicKey)}`, {
		method: 'DELETE'
	});
}

export function getKeys(): Promise<SigningKeysView> {
	return request<SigningKeysView>('/api/keys');
}

export function listBindings(): Promise<PendingBindingView[]> {
	return request<PendingBindingView[]>('/api/bindings');
}

export function approveBinding(id: string, groupId: string): Promise<NodeView> {
	return request<NodeView>(`/api/bindings/${encodeURIComponent(id)}/approve`, {
		method: 'POST',
		body: JSON.stringify({ group_id: groupId })
	});
}

export function rejectBinding(id: string): Promise<void> {
	return request<void>(`/api/bindings/${encodeURIComponent(id)}/reject`, {
		method: 'POST'
	});
}

export function listNodes(): Promise<NodeView[]> {
	return request<NodeView[]>('/api/nodes');
}

export function getNode(id: string): Promise<NodeDetailView> {
	return request<NodeDetailView>(`/api/nodes/${encodeURIComponent(id)}`);
}

export function deleteNode(id: string): Promise<void> {
	return request<void>(`/api/nodes/${encodeURIComponent(id)}`, {
		method: 'DELETE'
	});
}

export function updateNodePolicy(
	id: string,
	payload: {
		policy: Policy;
		custom_nix?: string;
		hardware_nix?: string;
		group_id?: string;
	}
): Promise<void> {
	return request<void>(`/api/nodes/${encodeURIComponent(id)}/policy`, {
		method: 'PUT',
		body: JSON.stringify(payload)
	});
}

export function rollbackNode(id: string, generationId?: string): Promise<RollbackResult> {
	return request<RollbackResult>(`/api/nodes/${encodeURIComponent(id)}/rollback`, {
		method: 'POST',
		body: JSON.stringify(generationId ? { generation_id: generationId } : {})
	});
}

export function listGroups(): Promise<GroupView[]> {
	return request<GroupView[]>('/api/groups');
}

export function getGroup(id: string): Promise<GroupView> {
	return request<GroupView>(`/api/groups/${encodeURIComponent(id)}`);
}

export function createGroup(name: string, channel?: string): Promise<GroupView> {
	return request<GroupView>('/api/groups', {
		method: 'POST',
		body: JSON.stringify({ name, channel: channel ?? '' })
	});
}

export function updateGroupPolicy(
	id: string,
	payload: {
		policy: Policy;
		custom_nix?: string;
		channel?: string;
	}
): Promise<void> {
	return request<void>(`/api/groups/${encodeURIComponent(id)}/policy`, {
		method: 'PUT',
		body: JSON.stringify(payload)
	});
}

export function evalPolicy(payload: {
	target_type: 'org' | 'group' | 'node';
	target_id: string;
	policy?: Policy;
	custom_nix?: string;
	hardware_nix?: string;
	channel?: string;
}): Promise<EvalDiffView> {
	return request<EvalDiffView>('/api/eval', {
		method: 'POST',
		body: JSON.stringify(payload)
	});
}

export function createBuild(payload: {
	target_type: 'group' | 'node';
	target_id: string;
	label?: string;
	deploy?: boolean;
	canary_node_ids?: string[];
}): Promise<GenerationView> {
	return request<GenerationView>('/api/builds', {
		method: 'POST',
		body: JSON.stringify(payload)
	});
}

export function listGenerations(
	targetType?: 'group' | 'node',
	targetId?: string
): Promise<GenerationView[]> {
	if (targetType && targetId) {
		const params = new URLSearchParams({ target_type: targetType, target_id: targetId });
		return request<GenerationView[]>(`/api/generations?${params.toString()}`);
	}
	return request<GenerationView[]>('/api/generations');
}

export function getGeneration(id: string): Promise<GenerationView> {
	return request<GenerationView>(`/api/generations/${encodeURIComponent(id)}`);
}

export function deployGeneration(id: string, nodeIds?: string[]): Promise<DeployResult> {
	return request<DeployResult>(`/api/generations/${encodeURIComponent(id)}/deploy`, {
		method: 'POST',
		body: JSON.stringify(nodeIds && nodeIds.length > 0 ? { node_ids: nodeIds } : {})
	});
}

export function listSecrets(
	scopeType?: 'org' | 'group' | 'node',
	scopeId?: string
): Promise<SecretMetaView[]> {
	if (scopeType && scopeId) {
		const params = new URLSearchParams({ scope_type: scopeType, scope_id: scopeId });
		return request<SecretMetaView[]>(`/api/secrets?${params.toString()}`);
	}
	return request<SecretMetaView[]>('/api/secrets');
}

export function setSecret(payload: {
	scope_type: 'org' | 'group' | 'node';
	scope_id: string;
	name: string;
	value: string;
}): Promise<SecretMetaView> {
	return request<SecretMetaView>('/api/secrets', {
		method: 'PUT',
		body: JSON.stringify(payload)
	});
}

export function deleteSecret(id: string): Promise<void> {
	return request<void>(`/api/secrets/${encodeURIComponent(id)}`, {
		method: 'DELETE'
	});
}

export function listAuditLogs(): Promise<AuditLogView[]> {
	return request<AuditLogView[]>('/api/audit');
}

export function searchPackages(
	query: string,
	kind: 'all' | 'nixpkgs' | 'flatpak' = 'all',
	channel?: string
): Promise<PackageSearchItem[]> {
	const params = new URLSearchParams({ q: query, kind });
	if (channel) params.set('channel', channel);
	return request<PackageSearchItem[]>(`/api/packages/search?${params.toString()}`);
}
