<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import PlusIcon from 'phosphor-svelte/lib/PlusIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import { clonePolicy, parsePort } from '#lib/policy.js';
	import type { GroupView, Policy } from '#lib/types.js';

	interface Props {
		targetType: 'org' | 'group' | 'node';
		policy: Policy;
		inheritedPolicy?: Policy;
		orgPolicy?: Policy;
		orgChannel?: string;
		orgName?: string;
		channel?: string;
		groupId?: string;
		groups?: GroupView[];
		onPolicyChange: (next: Policy) => void;
		onOrgNameChange?: (name: string) => void;
		onChannelChange?: (ch: string) => void;
		onGroupChange?: (gid: string) => void;
		onOpenPackageSearch: () => void;
	}

	let {
		targetType,
		policy,
		inheritedPolicy,
		orgPolicy,
		orgChannel = 'nixos-26.05',
		orgName = '',
		channel = 'nixos-26.05',
		groupId = '',
		groups = [],
		onPolicyChange,
		onOrgNameChange,
		onChannelChange,
		onGroupChange,
		onOpenPackageSearch
	}: Props = $props();

	let tcpInput = $state('');
	let udpInput = $state('');
	let portError = $state<string | null>(null);

	const quickTcpPorts = [22, 80, 443, 8080];
	const quickUdpPorts = [51820];
	const gcPresets = ['7d', '14d', '30d'];
	const unsetLabel = $derived(targetType === 'org' ? 'Default' : 'Inherit');

	function stringSource(list: string[] | undefined, value: string): 'org' | 'group' {
		if (targetType === 'group') return 'org';
		return list?.includes(value) ? 'org' : 'group';
	}

	function portSource(list: number[] | undefined, value: number): 'org' | 'group' {
		if (targetType === 'group') return 'org';
		return list?.includes(value) ? 'org' : 'group';
	}

	const localApps = $derived(policy.apps ?? []);
	const inheritedApps = $derived(
		(inheritedPolicy?.apps ?? [])
			.filter((a) => !localApps.includes(a))
			.map((name) => ({ name, source: stringSource(orgPolicy?.apps, name) }))
	);

	const localTcp = $derived(policy.network?.firewall?.allowedTCPPorts ?? []);
	const localUdp = $derived(policy.network?.firewall?.allowedUDPPorts ?? []);
	const inheritedTcp = $derived(
		(inheritedPolicy?.network?.firewall?.allowedTCPPorts ?? [])
			.filter((p) => !localTcp.includes(p))
			.map((port) => ({
				port,
				source: portSource(orgPolicy?.network?.firewall?.allowedTCPPorts, port)
			}))
	);
	const inheritedUdp = $derived(
		(inheritedPolicy?.network?.firewall?.allowedUDPPorts ?? [])
			.filter((p) => !localUdp.includes(p))
			.map((port) => ({
				port,
				source: portSource(orgPolicy?.network?.firewall?.allowedUDPPorts, port)
			}))
	);

	const fwEnable = $derived(policy.network?.firewall?.enable);
	const sshEnable = $derived(policy.ssh?.enable);
	const sshPassAuth = $derived(policy.ssh?.passwordAuthentication);
	const gcValue = $derived(policy.stability?.gcOlderThan ?? '');
	const limitValue = $derived(policy.stability?.configurationLimit);

	function mutate(fn: (draft: Policy) => void) {
		const next = clonePolicy(policy);
		fn(next);
		onPolicyChange(next);
	}

	function removeApp(name: string) {
		mutate((d) => {
			d.apps = (d.apps ?? []).filter((a) => a !== name);
		});
	}

	function setFirewallEnable(val: boolean | undefined) {
		mutate((d) => {
			d.network = d.network ?? {};
			d.network.firewall = d.network.firewall ?? {
				allowedTCPPorts: [],
				allowedUDPPorts: []
			};
			if (val === undefined) {
				delete d.network.firewall.enable;
			} else {
				d.network.firewall.enable = val;
			}
		});
	}

	function addPort(proto: 'tcp' | 'udp', raw: string) {
		const p = parsePort(raw);
		if (p === null) {
			portError = `Invalid ${proto.toUpperCase()} port: ${raw}`;
			return;
		}
		portError = null;
		mutate((d) => {
			d.network = d.network ?? {};
			d.network.firewall = d.network.firewall ?? {
				allowedTCPPorts: [],
				allowedUDPPorts: []
			};
			const list =
				proto === 'tcp'
					? d.network.firewall.allowedTCPPorts
					: d.network.firewall.allowedUDPPorts;
			if (!list.includes(p)) {
				list.push(p);
				list.sort((a, b) => a - b);
			}
		});
		if (proto === 'tcp') tcpInput = '';
		else udpInput = '';
	}

	function removePort(proto: 'tcp' | 'udp', port: number) {
		mutate((d) => {
			if (!d.network?.firewall) return;
			if (proto === 'tcp') {
				d.network.firewall.allowedTCPPorts = d.network.firewall.allowedTCPPorts.filter(
					(p) => p !== port
				);
			} else {
				d.network.firewall.allowedUDPPorts = d.network.firewall.allowedUDPPorts.filter(
					(p) => p !== port
				);
			}
		});
	}

	function setSshField(field: 'enable' | 'passwordAuthentication', val: boolean | undefined) {
		mutate((d) => {
			d.ssh = d.ssh ?? {};
			if (val === undefined) {
				delete d.ssh[field];
			} else {
				d.ssh[field] = val;
			}
		});
	}

	function setHostname(val: string) {
		mutate((d) => {
			const trimmed = val.trim();
			if (trimmed) d.hostname = trimmed;
			else delete d.hostname;
		});
	}

	function setGc(val: string) {
		mutate((d) => {
			d.stability = d.stability ?? {};
			const trimmed = val.trim();
			if (trimmed) d.stability.gcOlderThan = trimmed;
			else delete d.stability.gcOlderThan;
		});
	}

	function setConfigLimit(val: string) {
		mutate((d) => {
			d.stability = d.stability ?? {};
			const trimmed = val.trim();
			if (!trimmed) {
				delete d.stability.configurationLimit;
				return;
			}
			const n = Number(trimmed);
			if (Number.isInteger(n) && n >= 1) {
				d.stability.configurationLimit = n;
			}
		});
	}

	function toggleClass(active: boolean, kind: 'unset' | 'on' | 'off'): string {
		if (!active) return 'border border-transparent text-[#7d8794] hover:text-[#edf1f5]';
		if (kind === 'on') return 'border border-[#e8eef5] bg-[#e8eef5] text-[#090a0c]';
		if (kind === 'unset') return 'border border-[#26466d] bg-[#101b29] text-[#7ebae4]';
		return 'border border-[#323944] bg-[#1b1f25] text-[#edf1f5]';
	}

	function inheritedChipClass(source: 'org' | 'group'): string {
		return source === 'org'
			? 'border-[#253c5e] bg-[#0e1724] text-[#9ab6dc]'
			: 'border-[#26466d] bg-[#101b29] text-[#8fc4e8]';
	}
</script>

<div class="divide-y divide-[#22262d]">
	{#if targetType !== 'org'}
		<div class="flex flex-wrap items-center gap-3 bg-[#101215]/60 px-5 py-2 text-[11px] text-[#7d8794]">
			<span class="inline-flex items-center gap-1.5">
				<span class="h-1.5 w-1.5 rounded-full bg-[#4f80d8]"></span>
				<span class="text-[#9ab6dc]">Org inherited</span>
			</span>
			{#if targetType === 'node'}
				<span class="inline-flex items-center gap-1.5">
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					<span class="text-[#8fc4e8]">Group inherited</span>
				</span>
			{/if}
			<span class="inline-flex items-center gap-1.5">
				<span class="h-1.5 w-1.5 rounded-full bg-[#edf1f5]"></span>
				<span class="text-[#edf1f5]">Local override</span>
			</span>
		</div>
	{/if}

	<!-- Applications -->
	<div class="flex items-center justify-between gap-2 bg-[#101215] px-5 py-2">
		<div class="flex items-baseline gap-2.5">
			<h2 class="text-xs font-semibold text-[#edf1f5]">Applications</h2>
			<span class="font-mono text-[10px] text-[#7d8794]">
				{localApps.length + inheritedApps.length} packages
			</span>
		</div>
		<Button variant="secondary" size="xs" onclick={onOpenPackageSearch}>
			<PlusIcon size={12} />
			<span>Add package</span>
		</Button>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-start">
		<div>
			<div class="text-xs font-medium text-[#edf1f5]">nixpkgs</div>
			<div class="text-[11px] text-[#515a66]">System packages</div>
		</div>
		{#if localApps.length === 0 && inheritedApps.length === 0}
			<div class="text-xs text-[#515a66]">None</div>
		{:else}
			<div class="flex flex-wrap gap-1.5">
				{#each inheritedApps as app (app.name)}
					<span class="inline-flex items-center gap-1.5 rounded-[2px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(app.source)}">
						<span>{app.name}</span>
						<span class="font-sans text-[10px] opacity-75">
							{app.source === 'org' ? 'org' : 'group'}
						</span>
					</span>
				{/each}
				{#each localApps as app (app)}
					<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[11px] text-[#edf1f5]">
						<span>{app}</span>
						<button
							type="button"
							class="cursor-pointer text-[#7d8794] hover:text-[#e05858]"
							aria-label="Remove {app}"
							onclick={() => removeApp(app)}
						>
							<XIcon size={11} />
						</button>
					</span>
				{/each}
			</div>
		{/if}
	</div>

	<!-- Network -->
	<div class="bg-[#101215] px-5 py-2">
		<h2 class="text-xs font-semibold text-[#edf1f5]">Network</h2>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
		<div>
			<div class="text-xs font-medium text-[#edf1f5]">Firewall</div>
			<div class="font-mono text-[10px] text-[#515a66]">networking.firewall.enable</div>
		</div>
		<div>
			<div class="inline-flex gap-0.5 rounded-[2px] border border-[#323944] bg-[#060708] p-0.5 text-[11px] font-medium">
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(fwEnable === undefined, 'unset')}" onclick={() => setFirewallEnable(undefined)}>
					{unsetLabel}
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(fwEnable === true, 'on')}" onclick={() => setFirewallEnable(true)}>
					On
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(fwEnable === false, 'off')}" onclick={() => setFirewallEnable(false)}>
					Off
				</button>
			</div>
		</div>
	</div>

	{#if portError}
		<div class="bg-[#1f1012] px-5 py-2 text-xs text-[#e05858]">{portError}</div>
	{/if}

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-start">
		<div class="space-y-1.5">
			<div class="text-xs font-medium text-[#edf1f5]">TCP ports</div>
			<div class="flex flex-wrap gap-1">
				{#each quickTcpPorts as p (p)}
					{#if !localTcp.includes(p)}
						<button
							type="button"
							class="cursor-pointer rounded-[2px] border border-[#22262d] bg-[#060708] px-1.5 py-0 font-mono text-[10px] text-[#7d8794] hover:border-[#26466d] hover:text-[#7ebae4]"
							onclick={() => addPort('tcp', String(p))}
						>
							+{p}
						</button>
					{/if}
				{/each}
			</div>
		</div>
		<div class="flex flex-wrap items-center gap-1.5">
			{#each inheritedTcp as item (item.port)}
				<span class="rounded-[2px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(item.source)}">
					{item.port}
					<span class="ml-1 font-sans text-[10px] opacity-75">{item.source === 'org' ? 'org' : 'group'}</span>
				</span>
			{/each}
			{#each localTcp as p (p)}
				<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[11px] text-[#edf1f5]">
					<span>{p}</span>
					<button type="button" class="cursor-pointer text-[#7d8794] hover:text-[#e05858]" onclick={() => removePort('tcp', p)}>
						<XIcon size={11} />
					</button>
				</span>
			{/each}
			<form
				class="flex items-center gap-1"
				onsubmit={(e) => {
					e.preventDefault();
					if (tcpInput.trim()) addPort('tcp', tcpInput);
				}}
			>
				<input
					type="text"
					bind:value={tcpInput}
					placeholder="port"
					class="h-6 w-16 rounded-[2px] border border-[#323944] bg-[#060708] px-2 font-mono text-[11px] text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
				/>
				<Button type="submit" variant="outline" size="xs">Add</Button>
			</form>
		</div>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-start">
		<div class="space-y-1.5">
			<div class="text-xs font-medium text-[#edf1f5]">UDP ports</div>
			<div class="flex flex-wrap gap-1">
				{#each quickUdpPorts as p (p)}
					{#if !localUdp.includes(p)}
						<button
							type="button"
							class="cursor-pointer rounded-[2px] border border-[#22262d] bg-[#060708] px-1.5 py-0 font-mono text-[10px] text-[#7d8794] hover:border-[#26466d] hover:text-[#7ebae4]"
							onclick={() => addPort('udp', String(p))}
						>
							+{p}
						</button>
					{/if}
				{/each}
			</div>
		</div>
		<div class="flex flex-wrap items-center gap-1.5">
			{#each inheritedUdp as item (item.port)}
				<span class="rounded-[2px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(item.source)}">
					{item.port}
					<span class="ml-1 font-sans text-[10px] opacity-75">{item.source === 'org' ? 'org' : 'group'}</span>
				</span>
			{/each}
			{#each localUdp as p (p)}
				<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[11px] text-[#edf1f5]">
					<span>{p}</span>
					<button type="button" class="cursor-pointer text-[#7d8794] hover:text-[#e05858]" onclick={() => removePort('udp', p)}>
						<XIcon size={11} />
					</button>
				</span>
			{/each}
			<form
				class="flex items-center gap-1"
				onsubmit={(e) => {
					e.preventDefault();
					if (udpInput.trim()) addPort('udp', udpInput);
				}}
			>
				<input
					type="text"
					bind:value={udpInput}
					placeholder="port"
					class="h-6 w-16 rounded-[2px] border border-[#323944] bg-[#060708] px-2 font-mono text-[11px] text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
				/>
				<Button type="submit" variant="outline" size="xs">Add</Button>
			</form>
		</div>
	</div>

	<!-- SSH -->
	<div class="bg-[#101215] px-5 py-2">
		<h2 class="text-xs font-semibold text-[#edf1f5]">SSH</h2>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
		<div>
			<div class="text-xs font-medium text-[#edf1f5]">Enable OpenSSH</div>
			<div class="font-mono text-[10px] text-[#515a66]">services.openssh.enable</div>
		</div>
		<div>
			<div class="inline-flex gap-0.5 rounded-[2px] border border-[#323944] bg-[#060708] p-0.5 text-[11px] font-medium">
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshEnable === undefined, 'unset')}" onclick={() => setSshField('enable', undefined)}>
					{unsetLabel}
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshEnable === true, 'on')}" onclick={() => setSshField('enable', true)}>
					On
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshEnable === false, 'off')}" onclick={() => setSshField('enable', false)}>
					Off
				</button>
			</div>
		</div>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
		<div class="flex items-center gap-2">
			<span class="text-xs font-medium text-[#edf1f5]">Password auth</span>
			{#if sshPassAuth === true}
				<span class="rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-1.5 py-0.5 text-[10px] font-medium text-[#e0a038]">
					Warning
				</span>
			{/if}
		</div>
		<div>
			<div class="inline-flex gap-0.5 rounded-[2px] border border-[#323944] bg-[#060708] p-0.5 text-[11px] font-medium">
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshPassAuth === undefined, 'unset')}" onclick={() => setSshField('passwordAuthentication', undefined)}>
					{unsetLabel}
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshPassAuth === true, 'on')}" onclick={() => setSshField('passwordAuthentication', true)}>
					On
				</button>
				<button type="button" class="cursor-pointer rounded-[2px] px-2.5 py-0.5 {toggleClass(sshPassAuth === false, 'off')}" onclick={() => setSshField('passwordAuthentication', false)}>
					Off
				</button>
			</div>
		</div>
	</div>

	<!-- System -->
	<div class="bg-[#101215] px-5 py-2">
		<h2 class="text-xs font-semibold text-[#edf1f5]">System</h2>
	</div>

	{#if targetType === 'org'}
		<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="org-name-input" class="text-xs font-medium text-[#edf1f5]">Organization name</label>
			<input
				id="org-name-input"
				type="text"
				value={orgName}
				oninput={(e) => onOrgNameChange?.((e.currentTarget as HTMLInputElement).value)}
				placeholder="Organization"
				class="h-8 w-full max-w-sm rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
			/>
		</div>
	{:else}
		<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="hostname-override-input" class="text-xs font-medium text-[#edf1f5]">Hostname override</label>
			<input
				id="hostname-override-input"
				type="text"
				value={policy.hostname ?? ''}
				oninput={(e) => setHostname((e.currentTarget as HTMLInputElement).value)}
				placeholder={targetType === 'node' ? 'keep node hostname' : 'optional'}
				class="h-8 w-full max-w-sm rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
			/>
		</div>
	{/if}

	{#if targetType === 'org'}
		<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="org-channel-input" class="text-xs font-medium text-[#edf1f5]">Default Nix channel</label>
			<div>
				<input
					id="org-channel-input"
					type="text"
					list="deskix-channel-list"
					value={channel}
					placeholder="nixos-26.05 or commit rev"
					oninput={(e) => onChannelChange?.((e.currentTarget as HTMLInputElement).value)}
					class="h-8 w-full max-w-sm rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
				/>
				<datalist id="deskix-channel-list">
					<option value="nixos-26.05"></option>
					<option value="nixos-unstable"></option>
				</datalist>
			</div>
		</div>
	{:else if targetType === 'group'}
		<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="group-channel-input" class="text-xs font-medium text-[#edf1f5]">Nix channel</label>
			<div class="flex flex-wrap items-center gap-2">
				<input
					id="group-channel-input"
					type="text"
					list="deskix-channel-list"
					value={channel}
					placeholder="Inherit ({orgChannel || 'nixos-26.05'})"
					oninput={(e) => onChannelChange?.((e.currentTarget as HTMLInputElement).value)}
					class="h-8 w-full max-w-sm rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
				/>
				{#if channel}
					<Button variant="ghost" size="xs" onclick={() => onChannelChange?.('')}>
						Inherit
					</Button>
				{/if}
				<datalist id="deskix-channel-list">
					<option value="nixos-26.05"></option>
					<option value="nixos-unstable"></option>
				</datalist>
			</div>
		</div>
	{:else}
		<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="node-group-select" class="text-xs font-medium text-[#edf1f5]">Group</label>
			<select
				id="node-group-select"
				value={groupId}
				onchange={(e) => onGroupChange?.((e.currentTarget as HTMLSelectElement).value)}
				class="h-8 w-full max-w-sm rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
			>
				{#each groups as g (g.id)}
					<option value={g.id}>{g.name} ({g.id})</option>
				{/each}
			</select>
		</div>
	{/if}

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
		<div class="text-xs font-medium text-[#edf1f5]">GC older than</div>
		<div class="flex flex-wrap items-center gap-1.5">
			<input
				type="text"
				value={gcValue}
				oninput={(e) => setGc((e.currentTarget as HTMLInputElement).value)}
				placeholder={inheritedPolicy?.stability?.gcOlderThan ?? '7d'}
				class="h-8 w-20 rounded-[2px] border border-[#323944] bg-[#060708] px-2 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
			/>
			{#each gcPresets as preset (preset)}
				<button
					type="button"
					class="h-8 cursor-pointer rounded-[2px] border px-2 font-mono text-[11px] {gcValue === preset
						? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
						: 'border-[#22262d] bg-[#060708] text-[#7d8794] hover:text-[#edf1f5]'}"
					onclick={() => setGc(preset)}
				>
					{preset}
				</button>
			{/each}
		</div>
	</div>

	<div class="grid gap-2 bg-[#090a0c] px-5 py-3.5 sm:grid-cols-[200px_1fr] sm:items-center">
		<label for="boot-limit-input" class="text-xs font-medium text-[#edf1f5]">Boot config limit</label>
		<input
			id="boot-limit-input"
			type="number"
			min="1"
			max="100"
			value={limitValue ?? ''}
			oninput={(e) => setConfigLimit((e.currentTarget as HTMLInputElement).value)}
			placeholder={String(inheritedPolicy?.stability?.configurationLimit ?? 10)}
			class="h-8 w-24 rounded-[2px] border border-[#323944] bg-[#060708] px-2 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
		/>
	</div>
</div>
