import type { Policy } from './types.js';

export function emptyPolicy(): Policy {
	return {};
}

export function clonePolicy(p: Policy): Policy {
	return JSON.parse(JSON.stringify(p ?? {})) as Policy;
}

function uniqueStrings(items?: string[]): string[] {
	const seen = new Set<string>();
	const out: string[] = [];
	for (const raw of items ?? []) {
		const s = raw.trim();
		if (s && !seen.has(s)) {
			seen.add(s);
			out.push(s);
		}
	}
	return out;
}

function uniquePorts(items?: number[]): number[] {
	const seen = new Set<number>();
	const out: number[] = [];
	for (const p of items ?? []) {
		if (Number.isInteger(p) && p >= 1 && p <= 65535 && !seen.has(p)) {
			seen.add(p);
			out.push(p);
		}
	}
	return out;
}

export function cleanPolicyForSave(p: Policy): Policy {
	const out: Policy = {};
	const hostname = p.hostname?.trim();
	if (hostname) out.hostname = hostname;

	const apps = uniqueStrings(p.apps);
	if (apps.length > 0) out.apps = apps;

	const flatpaks = uniqueStrings(p.flatpaks);
	if (flatpaks.length > 0) out.flatpaks = flatpaks;

	const fw = p.network?.firewall;
	if (fw) {
		const tcp = uniquePorts(fw.allowedTCPPorts);
		const udp = uniquePorts(fw.allowedUDPPorts);
		if (fw.enable !== undefined || tcp.length > 0 || udp.length > 0) {
			out.network = {
				firewall: {
					...(fw.enable !== undefined ? { enable: fw.enable } : {}),
					allowedTCPPorts: tcp,
					allowedUDPPorts: udp
				}
			};
		}
	}

	const ssh = p.ssh;
	if (ssh && (ssh.enable !== undefined || ssh.passwordAuthentication !== undefined)) {
		out.ssh = {
			...(ssh.enable !== undefined ? { enable: ssh.enable } : {}),
			...(ssh.passwordAuthentication !== undefined
				? { passwordAuthentication: ssh.passwordAuthentication }
				: {})
		};
	}

	const st = p.stability;
	const gc = st?.gcOlderThan?.trim();
	const limit = st?.configurationLimit;
	if (gc || (limit !== undefined && Number.isInteger(limit) && limit >= 1)) {
		out.stability = {
			...(gc ? { gcOlderThan: gc } : {}),
			...(limit !== undefined && Number.isInteger(limit) && limit >= 1
				? { configurationLimit: limit }
				: {})
		};
	}

	const gpu = p.gpu;
	const driver = gpu?.driver?.trim();
	if (driver || gpu?.cuda) {
		out.gpu = {
			...(driver ? { driver } : {}),
			cuda: Boolean(gpu?.cuda)
		};
	}

	return out;
}

export function mergePolicies(base: Policy, overlay: Policy): Policy {
	const apps = uniqueStrings([...(base.apps ?? []), ...(overlay.apps ?? [])]);
	const flatpaks = uniqueStrings([...(base.flatpaks ?? []), ...(overlay.flatpaks ?? [])]);

	const bFw = base.network?.firewall;
	const oFw = overlay.network?.firewall;
	const network =
		bFw || oFw
			? {
					firewall: {
						enable: oFw?.enable ?? bFw?.enable,
						allowedTCPPorts: uniquePorts([
							...(bFw?.allowedTCPPorts ?? []),
							...(oFw?.allowedTCPPorts ?? [])
						]),
						allowedUDPPorts: uniquePorts([
							...(bFw?.allowedUDPPorts ?? []),
							...(oFw?.allowedUDPPorts ?? [])
						])
					}
				}
			: undefined;

	const ssh =
		base.ssh || overlay.ssh
			? {
					enable: overlay.ssh?.enable ?? base.ssh?.enable,
					passwordAuthentication:
						overlay.ssh?.passwordAuthentication ?? base.ssh?.passwordAuthentication
				}
			: undefined;

	const stability =
		base.stability || overlay.stability
			? {
					gcOlderThan: overlay.stability?.gcOlderThan ?? base.stability?.gcOlderThan,
					configurationLimit:
						overlay.stability?.configurationLimit ?? base.stability?.configurationLimit
				}
			: undefined;

	return cleanPolicyForSave({
		hostname: overlay.hostname ?? base.hostname,
		apps,
		flatpaks,
		network,
		ssh,
		stability,
		gpu: overlay.gpu ?? base.gpu
	});
}

export interface PolicyChangeItem {
	label: string;
	before: string;
	after: string;
}

export interface PolicyDiff {
	addedApps: string[];
	removedApps: string[];
	addedFlatpaks: string[];
	removedFlatpaks: string[];
	hostnameChange: PolicyChangeItem | null;
	firewallChanges: PolicyChangeItem[];
	sshChanges: PolicyChangeItem[];
	stabilityChanges: PolicyChangeItem[];
	gpuChanges: PolicyChangeItem[];
	addedTcpPorts: number[];
	removedTcpPorts: number[];
	addedUdpPorts: number[];
	removedUdpPorts: number[];
	customNixChanged: boolean;
	hardwareNixChanged: boolean;
	channelChange: PolicyChangeItem | null;
	hasChanges: boolean;
}

function fmtBool(v: boolean | undefined): string {
	return v === undefined ? 'inherit' : v ? 'on' : 'off';
}

export function diffPolicies(
	beforeRaw: Policy,
	afterRaw: Policy,
	opts?: {
		beforeCustom?: string;
		afterCustom?: string;
		beforeHardware?: string;
		afterHardware?: string;
		beforeChannel?: string;
		afterChannel?: string;
	}
): PolicyDiff {
	const before = cleanPolicyForSave(beforeRaw);
	const after = cleanPolicyForSave(afterRaw);

	const bApps = new Set(before.apps ?? []);
	const aApps = new Set(after.apps ?? []);
	const addedApps = [...aApps].filter((x) => !bApps.has(x));
	const removedApps = [...bApps].filter((x) => !aApps.has(x));

	const bFp = new Set(before.flatpaks ?? []);
	const aFp = new Set(after.flatpaks ?? []);
	const addedFlatpaks = [...aFp].filter((x) => !bFp.has(x));
	const removedFlatpaks = [...bFp].filter((x) => !aFp.has(x));

	const hostnameChange =
		(before.hostname ?? '') !== (after.hostname ?? '')
			? {
					label: 'hostname',
					before: before.hostname ?? 'auto',
					after: after.hostname ?? 'auto'
				}
			: null;

	const bFw = before.network?.firewall;
	const aFw = after.network?.firewall;
	const firewallChanges: PolicyChangeItem[] = [];
	if (bFw?.enable !== aFw?.enable) {
		firewallChanges.push({
			label: 'firewall',
			before: fmtBool(bFw?.enable),
			after: fmtBool(aFw?.enable)
		});
	}
	const bTcp = new Set(bFw?.allowedTCPPorts ?? []);
	const aTcp = new Set(aFw?.allowedTCPPorts ?? []);
	const addedTcpPorts = [...aTcp].filter((x) => !bTcp.has(x));
	const removedTcpPorts = [...bTcp].filter((x) => !aTcp.has(x));

	const bUdp = new Set(bFw?.allowedUDPPorts ?? []);
	const aUdp = new Set(aFw?.allowedUDPPorts ?? []);
	const addedUdpPorts = [...aUdp].filter((x) => !bUdp.has(x));
	const removedUdpPorts = [...bUdp].filter((x) => !aUdp.has(x));

	const sshChanges: PolicyChangeItem[] = [];
	if (before.ssh?.enable !== after.ssh?.enable) {
		sshChanges.push({
			label: 'SSH',
			before: fmtBool(before.ssh?.enable),
			after: fmtBool(after.ssh?.enable)
		});
	}
	if (before.ssh?.passwordAuthentication !== after.ssh?.passwordAuthentication) {
		sshChanges.push({
			label: 'SSH Password Auth',
			before: fmtBool(before.ssh?.passwordAuthentication),
			after: fmtBool(after.ssh?.passwordAuthentication)
		});
	}

	const stabilityChanges: PolicyChangeItem[] = [];
	if ((before.stability?.gcOlderThan ?? '') !== (after.stability?.gcOlderThan ?? '')) {
		stabilityChanges.push({
			label: 'GC Retention',
			before: before.stability?.gcOlderThan ?? 'default',
			after: after.stability?.gcOlderThan ?? 'default'
		});
	}
	if (before.stability?.configurationLimit !== after.stability?.configurationLimit) {
		stabilityChanges.push({
			label: 'Boot Limit',
			before: before.stability?.configurationLimit?.toString() ?? 'default',
			after: after.stability?.configurationLimit?.toString() ?? 'default'
		});
	}

	const gpuChanges: PolicyChangeItem[] = [];
	if ((before.gpu?.driver ?? '') !== (after.gpu?.driver ?? '')) {
		gpuChanges.push({
			label: 'GPU Driver',
			before: before.gpu?.driver ?? 'none',
			after: after.gpu?.driver ?? 'none'
		});
	}
	if (Boolean(before.gpu?.cuda) !== Boolean(after.gpu?.cuda)) {
		gpuChanges.push({
			label: 'CUDA',
			before: before.gpu?.cuda ? 'on' : 'off',
			after: after.gpu?.cuda ? 'on' : 'off'
		});
	}

	const customNixChanged =
		opts?.beforeCustom !== undefined &&
		opts?.afterCustom !== undefined &&
		opts.beforeCustom !== opts.afterCustom;

	const hardwareNixChanged =
		opts?.beforeHardware !== undefined &&
		opts?.afterHardware !== undefined &&
		opts.beforeHardware !== opts.afterHardware;

	const channelChange =
		opts?.beforeChannel !== undefined &&
		opts?.afterChannel !== undefined &&
		opts.beforeChannel !== opts.afterChannel
			? {
					label: 'channel',
					before: opts.beforeChannel || 'inherit',
					after: opts.afterChannel || 'inherit'
				}
			: null;

	const hasChanges =
		addedApps.length > 0 ||
		removedApps.length > 0 ||
		addedFlatpaks.length > 0 ||
		removedFlatpaks.length > 0 ||
		hostnameChange !== null ||
		firewallChanges.length > 0 ||
		addedTcpPorts.length > 0 ||
		removedTcpPorts.length > 0 ||
		addedUdpPorts.length > 0 ||
		removedUdpPorts.length > 0 ||
		sshChanges.length > 0 ||
		stabilityChanges.length > 0 ||
		gpuChanges.length > 0 ||
		customNixChanged ||
		hardwareNixChanged ||
		channelChange !== null;

	return {
		addedApps,
		removedApps,
		addedFlatpaks,
		removedFlatpaks,
		hostnameChange,
		firewallChanges,
		sshChanges,
		stabilityChanges,
		gpuChanges,
		addedTcpPorts,
		removedTcpPorts,
		addedUdpPorts,
		removedUdpPorts,
		customNixChanged,
		hardwareNixChanged,
		channelChange,
		hasChanges
	};
}

export function formatBindCode(code: string): string {
	return code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
}

export function shortGen(path: string): string {
	if (!path || path === 'unmanaged') return path || '-';
	const name = path.split('/').pop() ?? path;
	return name.length > 28 ? `${name.slice(0, 14)}...${name.slice(-12)}` : name;
}

export function formatUptime(secs: number): string {
	if (!secs) return '-';
	const d = Math.floor(secs / 86400);
	const h = Math.floor((secs % 86400) / 3600);
	const m = Math.floor((secs % 3600) / 60);
	if (d > 0) return `${d}d ${h}h`;
	return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

export function formatTime(unixSecs: number | null): string {
	if (!unixSecs) return '-';
	return new Date(unixSecs * 1000).toLocaleString();
}

export function formatRelative(unixSecs: number | null): string {
	if (!unixSecs) return '-';
	const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSecs);
	if (diff < 60) return `${diff}s ago`;
	if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
	if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
	return `${Math.floor(diff / 86400)}d ago`;
}

export function pct(used: number, total: number): number {
	if (!total || total <= 0) return 0;
	return Math.min(100, Math.max(0, Math.round((used / total) * 100)));
}

export function parsePort(raw: string): number | null {
	const trimmed = raw.trim();
	if (!/^\d+$/.test(trimmed)) return null;
	const n = Number(trimmed);
	return n >= 1 && n <= 65535 ? n : null;
}

export function statusColorClass(status: string): string {
	switch (status) {
		case 'online':
		case 'deployed':
			return 'border-[#1c4532] bg-[#0c1c15] text-[#34b87a]';
		case 'building':
		case 'pending':
		case 'rolled_back':
			return 'border-[#4d3a1a] bg-[#1c160b] text-[#e0a038]';
		case 'failed':
		case 'error':
			return 'border-[#522328] bg-[#1f1012] text-[#e05858]';
		case 'ready':
			return 'border-[#26466d] bg-[#101b29] text-[#7ebae4]';
		default:
			return 'border-[#22262d] bg-[#15181c] text-[#7d8794]';
	}
}

export function formatLabel(raw: string): string {
	return raw.replaceAll('_', ' ');
}

export function formatAuditAction(action: string): string {
	return action
		.split(/[._]/)
		.filter(Boolean)
		.map((part) => part.charAt(0).toUpperCase() + part.slice(1))
		.join(' ');
}
