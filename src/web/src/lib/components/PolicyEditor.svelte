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

	const driverOptions = $derived([
		{ value: '__inherit__', label: unsetLabel },
		{ value: '', label: 'None' },
		{ value: 'nvidia', label: 'nvidia' },
		{ value: 'nvidia-open', label: 'nvidia-open' },
		{ value: 'amd', label: 'amd' },
		{ value: 'intel', label: 'intel' }
	]);

	function stringSource(list: string[] | undefined, value: string): 'org' | 'group' {
		if (targetType === 'group') return 'org';
		return list?.includes(value) ? 'org' : 'group';
	}

	function portSource(list: number[] | undefined, value: number): 'org' | 'group' {
		if (targetType === 'group') return 'org';
		return list?.includes(value) ? 'org' : 'group';
	}

	const localApps = $derived(policy.apps ?? []);
	const localFlatpaks = $derived(policy.flatpaks ?? []);
	const inheritedApps = $derived(
		(inheritedPolicy?.apps ?? [])
			.filter((a) => !localApps.includes(a))
			.map((name) => ({ name, source: stringSource(orgPolicy?.apps, name) }))
	);
	const inheritedFlatpaks = $derived(
		(inheritedPolicy?.flatpaks ?? [])
			.filter((a) => !localFlatpaks.includes(a))
			.map((name) => ({ name, source: stringSource(orgPolicy?.flatpaks, name) }))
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
	const gpuDriver = $derived(
		policy.gpu?.driver === undefined ? '__inherit__' : (policy.gpu?.driver ?? '')
	);
	const gpuCuda = $derived(Boolean(policy.gpu?.cuda));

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

	function removeFlatpak(name: string) {
		mutate((d) => {
			d.flatpaks = (d.flatpaks ?? []).filter((a) => a !== name);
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

	function setGpuDriver(val: string) {
		mutate((d) => {
			if (val === '__inherit__') {
				delete d.gpu;
				return;
			}
			d.gpu = d.gpu ?? { cuda: false };
			if (val) d.gpu.driver = val;
			else delete d.gpu.driver;
		});
	}

	function setGpuCuda(cuda: boolean) {
		mutate((d) => {
			d.gpu = d.gpu ?? { cuda: false };
			d.gpu.cuda = cuda;
		});
	}

	function toggleClass(active: boolean, kind: 'unset' | 'on' | 'off'): string {
		if (!active) return 'text-[#8392a5] hover:text-[#eaf0f6]';
		if (kind === 'on') return 'bg-[#5277c3] text-[#f5f9fd]';
		if (kind === 'unset') return 'bg-[#132338] text-[#7ebae4]';
		return 'bg-[#1d2633] text-[#eaf0f6]';
	}

	function inheritedChipClass(source: 'org' | 'group'): string {
		return source === 'org'
			? 'border-[#2c4673] bg-[#0e192b] text-[#9eb5d9]'
			: 'border-[#2a4a73] bg-[#0f1f33] text-[#8fc4e8]';
	}
</script>

<div class="space-y-4 p-5">
	{#if targetType !== 'org'}
		<div class="flex flex-wrap items-center gap-2.5 text-[11px] text-[#8392a5]">
			<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2c4673] bg-[#0e192b] px-2 py-0.5 text-[#9eb5d9]">
				<span class="h-1.5 w-1.5 rounded-full bg-[#5277c3]"></span>
				<span>Org inherited</span>
			</span>
			{#if targetType === 'node'}
				<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#0f1f33] px-2 py-0.5 text-[#8fc4e8]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					<span>Group inherited</span>
				</span>
			{/if}
			<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#325785] bg-[#132338] px-2 py-0.5 text-[#eaf0f6]">
				<span class="h-1.5 w-1.5 rounded-full bg-[#eaf0f6]"></span>
				<span>Local override</span>
			</span>
		</div>
	{/if}

	<div class="divide-y divide-[#202938] overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
		<!-- Applications -->
		<div class="flex items-center justify-between gap-2 bg-[#0f131a] px-4 py-2">
			<div class="flex items-baseline gap-2.5">
				<h2 class="text-xs font-semibold text-[#eaf0f6]">Applications</h2>
				<span class="font-mono text-[10px] text-[#8392a5]">
					{localApps.length + inheritedApps.length} nix / {localFlatpaks.length + inheritedFlatpaks.length} flatpak
				</span>
			</div>
			<Button variant="secondary" size="xs" onclick={onOpenPackageSearch}>
				<PlusIcon size={12} />
				<span>Add package</span>
			</Button>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-start">
			<div>
				<div class="text-xs font-medium text-[#eaf0f6]">nixpkgs</div>
				<div class="text-[11px] text-[#556477]">System packages</div>
			</div>
			{#if localApps.length === 0 && inheritedApps.length === 0}
				<div class="text-xs text-[#556477]">None</div>
			{:else}
				<div class="flex flex-wrap gap-1.5">
					{#each inheritedApps as app (app.name)}
						<span class="inline-flex items-center gap-1.5 rounded-[3px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(app.source)}">
							<span>{app.name}</span>
							<span class="font-sans text-[10px] opacity-75">
								{app.source === 'org' ? 'org' : 'group'}
							</span>
						</span>
					{/each}
					{#each localApps as app (app)}
						<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#325785] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#eaf0f6]">
							<span>{app}</span>
							<button
								type="button"
								class="cursor-pointer text-[#8392a5] hover:text-[#df5a5a]"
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

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-start">
			<div>
				<div class="text-xs font-medium text-[#eaf0f6]">flatpak</div>
				<div class="text-[11px] text-[#556477]">Sandboxed desktop apps</div>
			</div>
			{#if localFlatpaks.length === 0 && inheritedFlatpaks.length === 0}
				<div class="text-xs text-[#556477]">None</div>
			{:else}
				<div class="flex flex-wrap gap-1.5">
					{#each inheritedFlatpaks as app (app.name)}
						<span class="inline-flex items-center gap-1.5 rounded-[3px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(app.source)}">
							<span>{app.name}</span>
							<span class="font-sans text-[10px] opacity-75">
								{app.source === 'org' ? 'org' : 'group'}
							</span>
						</span>
					{/each}
					{#each localFlatpaks as app (app)}
						<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#325785] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#eaf0f6]">
							<span>{app}</span>
							<button
								type="button"
								class="cursor-pointer text-[#8392a5] hover:text-[#df5a5a]"
								aria-label="Remove {app}"
								onclick={() => removeFlatpak(app)}
							>
								<XIcon size={11} />
							</button>
						</span>
					{/each}
				</div>
			{/if}
		</div>

		<!-- Network -->
		<div class="bg-[#0f131a] px-4 py-2">
			<h2 class="text-xs font-semibold text-[#eaf0f6]">Network</h2>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<div>
				<div class="text-xs font-medium text-[#eaf0f6]">Firewall</div>
				<div class="text-[11px] text-[#556477]">networking.firewall.enable</div>
			</div>
			<div>
				<div class="inline-flex gap-0.5 rounded-[3px] border border-[#2c394d] bg-[#080a0e] p-0.5 text-[11px] font-medium">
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
			<div class="bg-[#221114] px-4 py-2 text-xs text-[#df5a5a]">{portError}</div>
		{/if}

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-start">
			<div class="space-y-1">
				<div class="text-xs font-medium text-[#eaf0f6]">TCP ports</div>
				<div class="flex flex-wrap gap-1">
					{#each quickTcpPorts as p (p)}
						{#if !localTcp.includes(p)}
							<button
								type="button"
								class="cursor-pointer rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0 font-mono text-[10px] text-[#8392a5] hover:border-[#2a4a73] hover:text-[#7ebae4]"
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
					<span class="rounded-[3px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(item.source)}">
						{item.port}
						<span class="ml-1 font-sans text-[10px] opacity-75">{item.source === 'org' ? 'org' : 'group'}</span>
					</span>
				{/each}
				{#each localTcp as p (p)}
					<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#325785] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#eaf0f6]">
						<span>{p}</span>
						<button type="button" class="cursor-pointer text-[#8392a5] hover:text-[#df5a5a]" onclick={() => removePort('tcp', p)}>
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
						class="h-6 w-16 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2 font-mono text-[11px] text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
					/>
					<Button type="submit" variant="outline" size="xs">Add</Button>
				</form>
			</div>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-start">
			<div class="space-y-1">
				<div class="text-xs font-medium text-[#eaf0f6]">UDP ports</div>
				<div class="flex flex-wrap gap-1">
					{#each quickUdpPorts as p (p)}
						{#if !localUdp.includes(p)}
							<button
								type="button"
								class="cursor-pointer rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0 font-mono text-[10px] text-[#8392a5] hover:border-[#2a4a73] hover:text-[#7ebae4]"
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
					<span class="rounded-[3px] border px-2 py-0.5 font-mono text-[11px] {inheritedChipClass(item.source)}">
						{item.port}
						<span class="ml-1 font-sans text-[10px] opacity-75">{item.source === 'org' ? 'org' : 'group'}</span>
					</span>
				{/each}
				{#each localUdp as p (p)}
					<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#325785] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#eaf0f6]">
						<span>{p}</span>
						<button type="button" class="cursor-pointer text-[#8392a5] hover:text-[#df5a5a]" onclick={() => removePort('udp', p)}>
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
						class="h-6 w-16 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2 font-mono text-[11px] text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
					/>
					<Button type="submit" variant="outline" size="xs">Add</Button>
				</form>
			</div>
		</div>

		<!-- SSH -->
		<div class="bg-[#0f131a] px-4 py-2">
			<h2 class="text-xs font-semibold text-[#eaf0f6]">SSH</h2>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<div>
				<div class="text-xs font-medium text-[#eaf0f6]">Enable OpenSSH</div>
				<div class="text-[11px] text-[#556477]">services.openssh.enable</div>
			</div>
			<div>
				<div class="inline-flex gap-0.5 rounded-[3px] border border-[#2c394d] bg-[#080a0e] p-0.5 text-[11px] font-medium">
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

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<div class="flex items-center gap-2">
				<span class="text-xs font-medium text-[#eaf0f6]">Password auth</span>
				{#if sshPassAuth === true}
					<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
						Warning
					</span>
				{/if}
			</div>
			<div>
				<div class="inline-flex gap-0.5 rounded-[3px] border border-[#2c394d] bg-[#080a0e] p-0.5 text-[11px] font-medium">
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
		<div class="bg-[#0f131a] px-4 py-2">
			<h2 class="text-xs font-semibold text-[#eaf0f6]">System</h2>
		</div>

		{#if targetType === 'org'}
			<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
				<label for="org-name-input" class="text-xs font-medium text-[#eaf0f6]">Organization name</label>
				<input
					id="org-name-input"
					type="text"
					value={orgName}
					oninput={(e) => onOrgNameChange?.((e.currentTarget as HTMLInputElement).value)}
					placeholder="Organization"
					class="h-8 w-full max-w-sm rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
				/>
			</div>
		{:else}
			<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
				<label for="hostname-override-input" class="text-xs font-medium text-[#eaf0f6]">Hostname override</label>
				<input
					id="hostname-override-input"
					type="text"
					value={policy.hostname ?? ''}
					oninput={(e) => setHostname((e.currentTarget as HTMLInputElement).value)}
					placeholder={targetType === 'node' ? 'keep node hostname' : 'optional'}
					class="h-8 w-full max-w-sm rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
				/>
			</div>
		{/if}

		{#if targetType === 'org'}
			<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
				<label for="org-channel-input" class="text-xs font-medium text-[#eaf0f6]">Default Nix channel</label>
				<div>
					<input
						id="org-channel-input"
						type="text"
						list="deskix-channel-list"
						value={channel}
						placeholder="nixos-26.05 or commit rev"
						oninput={(e) => onChannelChange?.((e.currentTarget as HTMLInputElement).value)}
						class="h-8 w-full max-w-sm rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
					/>
					<datalist id="deskix-channel-list">
						<option value="nixos-26.05"></option>
						<option value="nixos-unstable"></option>
					</datalist>
				</div>
			</div>
		{:else if targetType === 'group'}
			<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
				<label for="group-channel-input" class="text-xs font-medium text-[#eaf0f6]">Nix channel</label>
				<div class="flex flex-wrap items-center gap-2">
					<input
						id="group-channel-input"
						type="text"
						list="deskix-channel-list"
						value={channel}
						placeholder="Inherit ({orgChannel || 'nixos-26.05'})"
						oninput={(e) => onChannelChange?.((e.currentTarget as HTMLInputElement).value)}
						class="h-8 w-full max-w-sm rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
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
			<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
				<label for="node-group-select" class="text-xs font-medium text-[#eaf0f6]">Group</label>
				<select
					id="node-group-select"
					value={groupId}
					onchange={(e) => onGroupChange?.((e.currentTarget as HTMLSelectElement).value)}
					class="h-8 w-full max-w-sm rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
				>
					{#each groups as g (g.id)}
						<option value={g.id}>{g.name} ({g.id})</option>
					{/each}
				</select>
			</div>
		{/if}

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<div class="text-xs font-medium text-[#eaf0f6]">GC older than</div>
			<div class="flex flex-wrap items-center gap-1.5">
				<input
					type="text"
					value={gcValue}
					oninput={(e) => setGc((e.currentTarget as HTMLInputElement).value)}
					placeholder={inheritedPolicy?.stability?.gcOlderThan ?? '7d'}
					class="h-8 w-20 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
				/>
				{#each gcPresets as preset (preset)}
					<button
						type="button"
						class="h-8 cursor-pointer rounded-[3px] border px-2 font-mono text-[11px] {gcValue === preset
							? 'border-[#2a4a73] bg-[#132338] text-[#7ebae4]'
							: 'border-[#202938] bg-[#080a0e] text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => setGc(preset)}
					>
						{preset}
					</button>
				{/each}
			</div>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="boot-limit-input" class="text-xs font-medium text-[#eaf0f6]">Boot config limit</label>
			<input
				id="boot-limit-input"
				type="number"
				min="1"
				max="100"
				value={limitValue ?? ''}
				oninput={(e) => setConfigLimit((e.currentTarget as HTMLInputElement).value)}
				placeholder={String(inheritedPolicy?.stability?.configurationLimit ?? 10)}
				class="h-8 w-24 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
			/>
		</div>

		<!-- GPU -->
		<div class="bg-[#0f131a] px-4 py-2">
			<h2 class="text-xs font-semibold text-[#eaf0f6]">GPU</h2>
		</div>

		<div class="grid gap-2 px-4 py-3 sm:grid-cols-[200px_1fr] sm:items-center">
			<label for="gpu-driver-select" class="text-xs font-medium text-[#eaf0f6]">Driver &amp; CUDA</label>
			<div class="flex flex-wrap items-center gap-5">
				<select
					id="gpu-driver-select"
					value={gpuDriver}
					onchange={(e) => setGpuDriver((e.currentTarget as HTMLSelectElement).value)}
					class="h-8 w-44 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
				>
					{#each driverOptions as opt (opt.value)}
						<option value={opt.value}>{opt.label}</option>
					{/each}
				</select>

				<label class="flex cursor-pointer items-center gap-2 text-xs font-medium text-[#eaf0f6]">
					<input
						type="checkbox"
						checked={gpuCuda}
						onchange={(e) => setGpuCuda((e.currentTarget as HTMLInputElement).checked)}
						class="h-3.5 w-3.5 accent-[#5277c3]"
					/>
					<span>CUDA</span>
				</label>
			</div>
		</div>
	</div>
</div>
