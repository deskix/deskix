<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { clonePolicy, parsePort } from '#lib/policy.js';
	import type { GroupView, Policy } from '#lib/types.js';

	interface Props {
		targetType: 'group' | 'node';
		policy: Policy;
		inheritedPolicy?: Policy;
		channel?: string;
		groupId?: string;
		groups?: GroupView[];
		onPolicyChange: (next: Policy) => void;
		onChannelChange?: (ch: string) => void;
		onGroupChange?: (gid: string) => void;
		onOpenPackageSearch: () => void;
	}

	let {
		targetType,
		policy,
		inheritedPolicy,
		channel = 'nixos-26.05',
		groupId = '',
		groups = [],
		onPolicyChange,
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
	const driverOptions = $derived(
		targetType === 'node'
			? [
					{ value: '__inherit__', label: 'Inherit' },
					{ value: '', label: 'None' },
					{ value: 'nvidia', label: 'nvidia' },
					{ value: 'nvidia-open', label: 'nvidia-open' },
					{ value: 'amd', label: 'amd' },
					{ value: 'intel', label: 'intel' }
				]
			: [
					{ value: '', label: 'None' },
					{ value: 'nvidia', label: 'nvidia' },
					{ value: 'nvidia-open', label: 'nvidia-open' },
					{ value: 'amd', label: 'amd' },
					{ value: 'intel', label: 'intel' }
				]
	);

	const localApps = $derived(policy.apps ?? []);
	const localFlatpaks = $derived(policy.flatpaks ?? []);
	const inheritedApps = $derived(
		(inheritedPolicy?.apps ?? []).filter((a) => !localApps.includes(a))
	);
	const inheritedFlatpaks = $derived(
		(inheritedPolicy?.flatpaks ?? []).filter((a) => !localFlatpaks.includes(a))
	);

	const localTcp = $derived(policy.network?.firewall?.allowedTCPPorts ?? []);
	const localUdp = $derived(policy.network?.firewall?.allowedUDPPorts ?? []);
	const inheritedTcp = $derived(
		(inheritedPolicy?.network?.firewall?.allowedTCPPorts ?? []).filter(
			(p) => !localTcp.includes(p)
		)
	);
	const inheritedUdp = $derived(
		(inheritedPolicy?.network?.firewall?.allowedUDPPorts ?? []).filter(
			(p) => !localUdp.includes(p)
		)
	);

	const fwEnable = $derived(policy.network?.firewall?.enable);
	const sshEnable = $derived(policy.ssh?.enable);
	const sshPassAuth = $derived(policy.ssh?.passwordAuthentication);
	const gcValue = $derived(policy.stability?.gcOlderThan ?? '');
	const limitValue = $derived(policy.stability?.configurationLimit);
	const gpuDriver = $derived(
		targetType === 'node' && policy.gpu?.driver === undefined
			? '__inherit__'
			: (policy.gpu?.driver ?? '')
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
</script>

<div class="space-y-4">
	<Card.Root class="shadow-none">
		<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
			<Card.Title class="text-sm">Apps & Flatpaks</Card.Title>
			<Button variant="outline" size="xs" onclick={onOpenPackageSearch}>
				+ Add (⌘K)
			</Button>
		</Card.Header>
		<Card.Content class="space-y-4 pt-4">
			<div class="space-y-2">
				<div class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					nixpkgs
				</div>
				{#if localApps.length === 0 && inheritedApps.length === 0}
					<div class="font-mono text-xs text-muted-foreground">None</div>
				{:else}
					<div class="flex flex-wrap gap-1.5">
						{#each inheritedApps as app (app)}
							<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs text-muted-foreground">
								{app}
								<span class="text-[10px]">group</span>
							</span>
						{/each}
						{#each localApps as app (app)}
							<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs text-foreground">
								{app}
								<button
									type="button"
									class="text-muted-foreground hover:text-destructive"
									aria-label="Remove {app}"
									onclick={() => removeApp(app)}
								>
									×
								</button>
							</span>
						{/each}
					</div>
				{/if}
			</div>

			<div class="space-y-2 border-t pt-3">
				<div class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					flatpak
				</div>
				{#if localFlatpaks.length === 0 && inheritedFlatpaks.length === 0}
					<div class="font-mono text-xs text-muted-foreground">None</div>
				{:else}
					<div class="flex flex-wrap gap-1.5">
						{#each inheritedFlatpaks as app (app)}
							<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs text-muted-foreground">
								{app}
								<span class="text-[10px]">group</span>
							</span>
						{/each}
						{#each localFlatpaks as app (app)}
							<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs text-foreground">
								{app}
								<button
									type="button"
									class="text-muted-foreground hover:text-destructive"
									aria-label="Remove {app}"
									onclick={() => removeFlatpak(app)}
								>
									×
								</button>
							</span>
						{/each}
					</div>
				{/if}
			</div>
		</Card.Content>
	</Card.Root>

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">Network & Firewall</Card.Title>
		</Card.Header>
		<Card.Content class="space-y-4 pt-4">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<span class="font-mono text-xs text-muted-foreground">Firewall</span>
				<div class="flex items-center border">
					{#if targetType === 'node'}
						<button
							type="button"
							class="px-2.5 py-1 font-mono text-xs {fwEnable === undefined
								? 'bg-primary text-primary-foreground'
								: 'text-muted-foreground hover:text-foreground'}"
							onclick={() => setFirewallEnable(undefined)}
						>
							Inherit
						</button>
					{/if}
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {fwEnable === true
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setFirewallEnable(true)}
					>
						On
					</button>
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {fwEnable === false
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setFirewallEnable(false)}
					>
						Off
					</button>
				</div>
			</div>

			{#if portError}
				<div class="border border-destructive/40 px-2.5 py-1.5 font-mono text-xs text-destructive">
					{portError}
				</div>
			{/if}

			<div class="space-y-2">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<span class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						TCP Ports
					</span>
					<div class="flex items-center gap-1">
						{#each quickTcpPorts as p (p)}
							{#if !localTcp.includes(p)}
								<button
									type="button"
									class="border px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:text-foreground"
									onclick={() => addPort('tcp', String(p))}
								>
									+{p}
								</button>
							{/if}
						{/each}
					</div>
				</div>
				<div class="flex flex-wrap items-center gap-1.5">
					{#each inheritedTcp as p (p)}
						<span class="border bg-black px-2 py-0.5 font-mono text-xs text-muted-foreground">
							{p} <span class="text-[10px]">group</span>
						</span>
					{/each}
					{#each localTcp as p (p)}
						<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs">
							{p}
							<button
								type="button"
								class="text-muted-foreground hover:text-destructive"
								onclick={() => removePort('tcp', p)}
							>
								×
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
							class="h-7 w-20 border bg-black px-2 font-mono text-xs outline-none focus:border-ring"
						/>
						<Button type="submit" variant="outline" size="xs">Add</Button>
					</form>
				</div>
			</div>

			<div class="space-y-2 border-t pt-3">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<span class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						UDP Ports
					</span>
					<div class="flex items-center gap-1">
						{#each quickUdpPorts as p (p)}
							{#if !localUdp.includes(p)}
								<button
									type="button"
									class="border px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:text-foreground"
									onclick={() => addPort('udp', String(p))}
								>
									+{p}
								</button>
							{/if}
						{/each}
					</div>
				</div>
				<div class="flex flex-wrap items-center gap-1.5">
					{#each inheritedUdp as p (p)}
						<span class="border bg-black px-2 py-0.5 font-mono text-xs text-muted-foreground">
							{p} <span class="text-[10px]">group</span>
						</span>
					{/each}
					{#each localUdp as p (p)}
						<span class="inline-flex items-center gap-1.5 border bg-black px-2 py-0.5 font-mono text-xs">
							{p}
							<button
								type="button"
								class="text-muted-foreground hover:text-destructive"
								onclick={() => removePort('udp', p)}
							>
								×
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
							class="h-7 w-20 border bg-black px-2 font-mono text-xs outline-none focus:border-ring"
						/>
						<Button type="submit" variant="outline" size="xs">Add</Button>
					</form>
				</div>
			</div>
		</Card.Content>
	</Card.Root>

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">SSH</Card.Title>
		</Card.Header>
		<Card.Content class="space-y-3 pt-4">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<span class="font-mono text-xs text-muted-foreground">Enable OpenSSH</span>
				<div class="flex items-center border">
					{#if targetType === 'node'}
						<button
							type="button"
							class="px-2.5 py-1 font-mono text-xs {sshEnable === undefined
								? 'bg-primary text-primary-foreground'
								: 'text-muted-foreground hover:text-foreground'}"
							onclick={() => setSshField('enable', undefined)}
						>
							Inherit
						</button>
					{/if}
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {sshEnable === true
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setSshField('enable', true)}
					>
						On
					</button>
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {sshEnable === false
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setSshField('enable', false)}
					>
						Off
					</button>
				</div>
			</div>

			<div class="flex flex-wrap items-center justify-between gap-2">
				<div class="flex items-center gap-2">
					<span class="font-mono text-xs text-muted-foreground">Password Auth</span>
					{#if sshPassAuth === true}
						<span class="border border-amber-500/40 px-1.5 py-0 font-mono text-[10px] text-amber-400">
							password auth enabled
						</span>
					{/if}
				</div>
				<div class="flex items-center border">
					{#if targetType === 'node'}
						<button
							type="button"
							class="px-2.5 py-1 font-mono text-xs {sshPassAuth === undefined
								? 'bg-primary text-primary-foreground'
								: 'text-muted-foreground hover:text-foreground'}"
							onclick={() => setSshField('passwordAuthentication', undefined)}
						>
							Inherit
						</button>
					{/if}
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {sshPassAuth === true
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setSshField('passwordAuthentication', true)}
					>
						On
					</button>
					<button
						type="button"
						class="px-2.5 py-1 font-mono text-xs {sshPassAuth === false
							? 'bg-primary text-primary-foreground'
							: 'text-muted-foreground hover:text-foreground'}"
						onclick={() => setSshField('passwordAuthentication', false)}
					>
						Off
					</button>
				</div>
			</div>
		</Card.Content>
	</Card.Root>

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">Stability & System</Card.Title>
		</Card.Header>
		<Card.Content class="grid gap-4 pt-4 sm:grid-cols-2">
			<label class="space-y-1.5">
				<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					Hostname Override
				</span>
				<input
					type="text"
					value={policy.hostname ?? ''}
					oninput={(e) => setHostname((e.currentTarget as HTMLInputElement).value)}
					placeholder={targetType === 'node' ? 'keep node hostname' : 'optional'}
					class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
				/>
			</label>

			{#if targetType === 'group'}
				<label class="space-y-1.5">
					<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						Nix Channel
					</span>
					<input
						type="text"
						list="deskix-channel-list"
						value={channel}
						oninput={(e) => onChannelChange?.((e.currentTarget as HTMLInputElement).value)}
						class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
					/>
					<datalist id="deskix-channel-list">
						<option value="nixos-26.05"></option>
						<option value="nixos-unstable"></option>
					</datalist>
				</label>
			{:else}
				<label class="space-y-1.5">
					<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						Group
					</span>
					<select
						value={groupId}
						onchange={(e) => onGroupChange?.((e.currentTarget as HTMLSelectElement).value)}
						class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
					>
						{#each groups as g (g.id)}
							<option value={g.id}>{g.name} ({g.id})</option>
						{/each}
					</select>
				</label>
			{/if}

			<div class="space-y-1.5">
				<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					GC Older Than
				</span>
				<div class="flex items-center gap-1.5">
					<input
						type="text"
						value={gcValue}
						oninput={(e) => setGc((e.currentTarget as HTMLInputElement).value)}
						placeholder={inheritedPolicy?.stability?.gcOlderThan ?? '7d'}
						class="h-8 w-24 border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
					/>
					{#each gcPresets as preset (preset)}
						<button
							type="button"
							class="h-8 border px-2 font-mono text-[11px] {gcValue === preset
								? 'border-foreground bg-secondary text-foreground'
								: 'text-muted-foreground hover:text-foreground'}"
							onclick={() => setGc(preset)}
						>
							{preset}
						</button>
					{/each}
				</div>
			</div>

			<label class="space-y-1.5">
				<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					Boot Configuration Limit
				</span>
				<input
					type="number"
					min="1"
					max="100"
					value={limitValue ?? ''}
					oninput={(e) => setConfigLimit((e.currentTarget as HTMLInputElement).value)}
					placeholder={String(inheritedPolicy?.stability?.configurationLimit ?? 10)}
					class="h-8 w-28 border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
				/>
			</label>
		</Card.Content>
	</Card.Root>

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">GPU</Card.Title>
		</Card.Header>
		<Card.Content class="flex flex-wrap items-center gap-6 pt-4">
			<label class="space-y-1.5">
				<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
					Driver
				</span>
				<select
					value={gpuDriver}
					onchange={(e) => setGpuDriver((e.currentTarget as HTMLSelectElement).value)}
					class="h-8 w-40 border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
				>
					{#each driverOptions as opt (opt.value)}
						<option value={opt.value}>{opt.label}</option>
					{/each}
				</select>
			</label>

			<label class="mt-5 flex items-center gap-2 font-mono text-xs">
				<input
					type="checkbox"
					checked={gpuCuda}
					onchange={(e) => setGpuCuda((e.currentTarget as HTMLInputElement).checked)}
					class="h-3.5 w-3.5 accent-white"
				/>
				CUDA
			</label>
		</Card.Content>
	</Card.Root>
</div>
