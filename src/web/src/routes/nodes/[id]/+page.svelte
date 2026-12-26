<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import {
		createBuild,
		getGroup,
		getNode,
		getOrg,
		listGenerations,
		listGroups,
		rollbackNode,
		updateNodePolicy
	} from '#lib/api.js';
	import DryRunDrawer from '#lib/components/DryRunDrawer.svelte';
	import GenerationsTimeline from '#lib/components/GenerationsTimeline.svelte';
	import LogStreamDrawer from '#lib/components/LogStreamDrawer.svelte';
	import MeterBar from '#lib/components/MeterBar.svelte';
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import Sparkline from '#lib/components/Sparkline.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import ArrowCounterClockwiseIcon from 'phosphor-svelte/lib/ArrowCounterClockwiseIcon';
	import CaretRightIcon from 'phosphor-svelte/lib/CaretRightIcon';
	import ClockCounterClockwiseIcon from 'phosphor-svelte/lib/ClockCounterClockwiseIcon';
	import CodeIcon from 'phosphor-svelte/lib/CodeIcon';
	import HardDrivesIcon from 'phosphor-svelte/lib/HardDrivesIcon';
	import KeyIcon from 'phosphor-svelte/lib/KeyIcon';
	import SlidersHorizontalIcon from 'phosphor-svelte/lib/SlidersHorizontalIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import {
		cleanPolicyForSave,
		clonePolicy,
		formatUptime,
		mergePolicies,
		pct,
		shortGen
	} from '#lib/policy.js';
	import type {
		GenerationView,
		GroupView,
		NodeDetailView,
		OrgSettingsView,
		Policy
	} from '#lib/types.js';

	const nodeId = $derived(page.params.id ?? '');

	let org = $state<OrgSettingsView | null>(null);
	let node = $state<NodeDetailView | null>(null);
	let group = $state<GroupView | null>(null);
	let allGroups = $state<GroupView[]>([]);
	let generations = $state<GenerationView[]>([]);
	let activeTab = $state<'policy' | 'nix' | 'secrets' | 'generations' | 'hardware'>('policy');

	const effectiveParentPolicy = $derived(mergePolicies(org?.policy ?? {}, group?.policy ?? {}));
	const effectiveChannel = $derived(group?.channel || org?.channel || 'nixos-26.05');

	let savedPolicy = $state<Policy>({});
	let draftPolicy = $state<Policy>({});
	let savedCustomNix = $state('');
	let draftCustomNix = $state('');
	let savedHardwareNix = $state('');
	let draftHardwareNix = $state('');
	let savedGroupId = $state('');
	let draftGroupId = $state('');
	let cpuHistory = $state<number[]>([]);
	let ramHistory = $state<number[]>([]);
	const HISTORY_LIMIT = 24;

	function pushTelemetrySample(cpuPctVal: number, ramPctVal: number) {
		const cpu = Math.min(100, Math.round(cpuPctVal));
		const ram = Math.min(100, Math.max(0, Math.round(ramPctVal)));
		cpuHistory = [...cpuHistory, cpu].slice(-HISTORY_LIMIT);
		ramHistory = [...ramHistory, ram].slice(-HISTORY_LIMIT);
	}

	let loading = $state(true);
	let saving = $state(false);
	let rollingBack = $state(false);
	let errorMsg = $state<string | null>(null);
	let noticeMsg = $state<string | null>(null);
	let noticeTimer: ReturnType<typeof setTimeout> | null = null;

	function clearNotice() {
		if (noticeTimer) {
			clearTimeout(noticeTimer);
			noticeTimer = null;
		}
		noticeMsg = null;
	}

	function showNotice(msg: string) {
		clearNotice();
		noticeMsg = msg;
		noticeTimer = setTimeout(() => {
			noticeMsg = null;
			noticeTimer = null;
		}, 3000);
	}

	let showPkgSearch = $state(false);
	let showDryRun = $state(false);
	let activeLogGenId = $state<string | null>(null);
	let lastLoadedId = $state('');

	const isDirty = $derived(
		JSON.stringify(cleanPolicyForSave(savedPolicy)) !==
			JSON.stringify(cleanPolicyForSave(draftPolicy)) ||
			savedCustomNix !== draftCustomNix ||
			savedHardwareNix !== draftHardwareNix ||
			savedGroupId !== draftGroupId
	);

	function filterRelevantGenerations(all: GenerationView[], nId: string, gId: string): GenerationView[] {
		return all.filter(
			(g) =>
				(g.target_type === 'node' && g.target_id === nId) ||
				(g.target_type === 'group' && g.target_id === gId)
		);
	}

	async function loadAll(syncDraft: boolean) {
		if (!nodeId) return;
		try {
			const [o, n, groups, allGens] = await Promise.all([
				getOrg().catch(() => null),
				getNode(nodeId),
				listGroups(),
				listGenerations()
			]);
			org = o;
			node = n;
			allGroups = groups;
			pushTelemetrySample(
				n.telemetry.cpu_percent,
				pct(n.telemetry.ram_used_mb, n.telemetry.ram_total_mb)
			);
			const targetGroupId = syncDraft ? n.group_id : draftGroupId || n.group_id;
			group = await getGroup(targetGroupId).catch(() => null);
			generations = filterRelevantGenerations(allGens, n.id, n.group_id);

			if (syncDraft) {
				savedPolicy = clonePolicy(n.policy);
				draftPolicy = clonePolicy(n.policy);
				savedCustomNix = n.custom_nix ?? '';
				draftCustomNix = n.custom_nix ?? '';
				savedHardwareNix = n.hardware_nix ?? '';
				draftHardwareNix = n.hardware_nix ?? '';
				savedGroupId = n.group_id;
				draftGroupId = n.group_id;
			}
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load node';
		} finally {
			loading = false;
		}
	}

	async function pollTelemetryOnly() {
		if (!nodeId || !node) return;
		try {
			const latest = await getNode(nodeId);
			const pathChanged =
				latest.current_store_path !== node.current_store_path ||
				latest.desired_store_path !== node.desired_store_path;
			const hasInFlightGen = generations.some(
				(g) => g.status === 'building' || g.status === 'ready'
			);
			const latestHw = latest.hardware_nix ?? '';
			if (savedHardwareNix === draftHardwareNix && latestHw !== savedHardwareNix) {
				savedHardwareNix = latestHw;
				draftHardwareNix = latestHw;
			}
			node = {
				...node,
				status: latest.status,
				last_seen: latest.last_seen,
				telemetry: latest.telemetry,
				current_store_path: latest.current_store_path,
				desired_store_path: latest.desired_store_path,
				hardware_nix: latestHw
			};
			pushTelemetrySample(
				latest.telemetry.cpu_percent,
				pct(latest.telemetry.ram_used_mb, latest.telemetry.ram_total_mb)
			);
			if (pathChanged || hasInFlightGen || activeTab === 'generations') {
				await refreshGenerations();
			}
		} catch {
			// ignore transient poll failures
		}
	}

	async function refreshGenerations() {
		if (!node) return;
		const allGens = await listGenerations();
		generations = filterRelevantGenerations(allGens, node.id, node.group_id);
	}

	async function handleGroupChange(newGid: string) {
		draftGroupId = newGid;
		group = await getGroup(newGid).catch(() => null);
	}

	async function handleSave(): Promise<boolean> {
		if (!nodeId) return false;
		saving = true;
		errorMsg = null;
		clearNotice();
		try {
			const cleaned = cleanPolicyForSave(draftPolicy);
			await updateNodePolicy(nodeId, {
				policy: cleaned,
				custom_nix: draftCustomNix,
				hardware_nix: draftHardwareNix,
				group_id: draftGroupId !== savedGroupId ? draftGroupId : undefined
			});
			savedPolicy = clonePolicy(cleaned);
			draftPolicy = clonePolicy(cleaned);
			savedCustomNix = draftCustomNix;
			savedHardwareNix = draftHardwareNix;
			savedGroupId = draftGroupId;
			if (node) node = { ...node, group_id: draftGroupId };
			await refreshGenerations();
			showNotice('Saved');
			return true;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'save failed';
			return false;
		} finally {
			saving = false;
		}
	}

	async function handleRollback() {
		if (!nodeId) return;
		rollingBack = true;
		errorMsg = null;
		clearNotice();
		try {
			const res = await rollbackNode(nodeId);
			showNotice(`Rollback queued -> ${shortGen(res.store_path)}`);
			await refreshGenerations();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'rollback failed';
		} finally {
			rollingBack = false;
		}
	}

	async function handleExecuteBuild(opts: { label: string; deploy: boolean }) {
		if (isDirty) {
			const ok = await handleSave();
			if (!ok) throw new Error(errorMsg ?? 'save failed');
		}
		const gen = await createBuild({
			target_type: 'node',
			target_id: nodeId,
			label: opts.label || undefined,
			deploy: opts.deploy
		});
		await refreshGenerations();
		activeLogGenId = gen.id;
	}

	function addApp(name: string) {
		const next = clonePolicy(draftPolicy);
		next.apps = next.apps ?? [];
		if (!next.apps.includes(name)) next.apps.push(name);
		draftPolicy = next;
	}

	function removeApp(name: string) {
		const next = clonePolicy(draftPolicy);
		next.apps = (next.apps ?? []).filter((a) => a !== name);
		draftPolicy = next;
	}

	function addFlatpak(id: string) {
		const next = clonePolicy(draftPolicy);
		next.flatpaks = next.flatpaks ?? [];
		if (!next.flatpaks.includes(id)) next.flatpaks.push(id);
		draftPolicy = next;
	}

	function removeFlatpak(id: string) {
		const next = clonePolicy(draftPolicy);
		next.flatpaks = (next.flatpaks ?? []).filter((a) => a !== id);
		draftPolicy = next;
	}

	function onGlobalKeydown(e: KeyboardEvent) {
		if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
			e.preventDefault();
			showPkgSearch = true;
		}
	}

	$effect(() => {
		const id = nodeId;
		if (id && id !== lastLoadedId) {
			lastLoadedId = id;
			loading = true;
			void loadAll(true);
		}
	});

	onMount(() => {
		const timer = setInterval(() => void pollTelemetryOnly(), 3000);
		return () => {
			clearInterval(timer);
			if (noticeTimer) clearTimeout(noticeTimer);
		};
	});
</script>

<svelte:window onkeydown={onGlobalKeydown} />

<div class="flex flex-1 flex-col">
	{#if loading}
		<div class="py-16 text-center text-xs text-[#869ab2]">Loading...</div>
	{:else if !node}
		<div class="border-b border-[#55252b] bg-[#241215] px-5 py-4 text-xs text-[#df5a5a]">
			{errorMsg ?? 'Node not found.'}
		</div>
	{:else}
		{@const cpuPct = Math.min(100, Math.round(node.telemetry.cpu_percent))}
		{@const ramPct = pct(node.telemetry.ram_used_mb, node.telemetry.ram_total_mb)}
		{@const diskPct = pct(node.telemetry.disk_used_gb, node.telemetry.disk_total_gb)}
		{@const ramUsedG = (node.telemetry.ram_used_mb / 1024).toFixed(1)}
		{@const ramTotalG = (node.telemetry.ram_total_mb / 1024).toFixed(1)}
		{@const activeGen = node.current_store_path || node.telemetry.active_generation}
		{@const isUnmanaged = !activeGen || activeGen === 'unmanaged'}
		{@const isSwitching =
			Boolean(node.desired_store_path) &&
			node.desired_store_path !== node.current_store_path}

		<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a]/70 px-5 py-2.5">
			<div class="flex flex-wrap items-center gap-2.5">
				<span class="h-2 w-2 rounded-full {isSwitching ? 'bg-[#d99b38]' : node.status === 'online' ? 'bg-[#38b27a]' : 'bg-[#4c5b6e]'}"></span>
				<h1 class="font-mono text-sm font-semibold text-[#eaf0f6]">
					{node.hostname}
				</h1>
				<span class="text-[11px] {node.status === 'online' ? 'text-[#38b27a]' : 'text-[#8392a5]'}">
					{node.status}
				</span>
				{#if isDirty}
					<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
						Unsaved
					</span>
				{/if}
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<Button variant="outline" size="xs" disabled={rollingBack} onclick={handleRollback}>
					<ArrowCounterClockwiseIcon size={12} />
					<span>Rollback</span>
				</Button>
				<Button variant="outline" size="xs" disabled={saving || !isDirty} onclick={handleSave}>
					{saving ? 'Saving...' : 'Save'}
				</Button>
				<Button variant="outline" size="xs" onclick={() => (showDryRun = true)}>
					Dry run
				</Button>
				<Button size="xs" onclick={() => (showDryRun = true)}>
					Build
				</Button>
			</div>
		</div>

		<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a] px-5 py-2">
			<div class="flex flex-wrap items-center gap-2 text-xs">
				<a
					href="/org"
					class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#141923] px-2 py-0.5 text-[11px] font-medium text-[#c2cedb] hover:border-[#5277c3] hover:text-[#eaf0f6]"
				>
					<span class="h-1.5 w-1.5 rounded-full bg-[#5277c3]"></span>
					<span>{org?.name || 'Organization'}</span>
				</a>
				<CaretRightIcon size={12} class="text-[#556477]" />
				<a
					href="/groups/{node.group_id}"
					class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#7ebae4] hover:bg-[#182e4a]"
				>
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					<span>{group?.name || node.group_id}</span>
				</a>
				<CaretRightIcon size={12} class="text-[#556477]" />
				{#if isSwitching}
					<code class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-2 py-0.5 font-mono text-[11px] text-[#d99b38]" title={node.desired_store_path}>
						{shortGen(activeGen)} -&gt; {shortGen(node.desired_store_path)}
					</code>
				{:else if isUnmanaged}
					<code class="rounded-[3px] border border-[#202938] bg-[#080a0e] px-2 py-0.5 font-mono text-[11px] text-[#8392a5]">
						Unmanaged
					</code>
				{:else}
					<code class="rounded-[3px] border border-[#1f4b37] bg-[#0c1f17] px-2 py-0.5 font-mono text-[11px] text-[#38b27a]" title={activeGen}>
						{shortGen(activeGen)}
					</code>
				{/if}
			</div>

			<div class="flex flex-wrap items-center gap-5 font-mono text-[11px]">
				<div class="flex items-center gap-2">
					<Sparkline values={cpuHistory} width={64} height={20} label="CPU" />
					<div>
						<span class="text-[#8392a5]">CPU </span>
						<span class={cpuPct >= 95 ? 'text-[#df5a5a]' : cpuPct >= 85 ? 'text-[#d99b38]' : 'text-[#eaf0f6]'}>
							{node.telemetry.cpu_percent.toFixed(1)}%
						</span>
					</div>
				</div>

				<div class="flex items-center gap-2">
					<Sparkline values={ramHistory} width={64} height={20} label="RAM" />
					<div>
						<span class="text-[#8392a5]">RAM </span>
						<span class={ramPct >= 95 ? 'text-[#df5a5a]' : ramPct >= 85 ? 'text-[#d99b38]' : 'text-[#eaf0f6]'}>
							{ramUsedG}/{ramTotalG}G
						</span>
					</div>
				</div>

				<div class="flex items-center gap-2">
					<span class="text-[#8392a5]">Disk</span>
					<MeterBar percent={diskPct} warnAt={75} dangerAt={85} widthClass="w-12" />
					<span class={diskPct >= 85 ? 'text-[#df5a5a]' : diskPct >= 75 ? 'text-[#d99b38]' : 'text-[#c2cedb]'}>
						{node.telemetry.disk_used_gb.toFixed(0)}/{node.telemetry.disk_total_gb.toFixed(0)}G
					</span>
				</div>

				<div class="hidden text-[#8392a5] 2xl:block">
					{node.hardware.os_version} / up {formatUptime(node.telemetry.uptime_secs)}
				</div>
			</div>
		</div>

		{#if errorMsg}
			<div class="border-b border-[#59262c] bg-[#221114] px-5 py-2 text-xs text-[#df5a5a]">
				{errorMsg}
			</div>
		{/if}
		{#if noticeMsg}
			<div class="flex items-center justify-between gap-3 border-b border-[#1f4b37] bg-[#0c1f17] px-5 py-2 text-xs text-[#38b27a]">
				<span>{noticeMsg}</span>
				<button
					type="button"
					aria-label="Dismiss"
					class="cursor-pointer text-[#38b27a]/70 hover:text-[#38b27a]"
					onclick={clearNotice}
				>
					<XIcon size={13} />
				</button>
			</div>
		{/if}

		<div class="grid flex-1 xl:grid-cols-[1fr_360px]">
			<div class="flex min-w-0 flex-col xl:border-r xl:border-[#202938]">
				<nav class="flex items-center gap-1 overflow-x-auto border-b border-[#202938] bg-[#0f131a] px-5">
					<button
						type="button"
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'policy'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'policy')}
					>
						<SlidersHorizontalIcon size={13} />
						<span>Settings</span>
					</button>
					<button
						type="button"
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'secrets'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'secrets')}
					>
						<KeyIcon size={13} />
						<span>Secrets</span>
					</button>
					<button
						type="button"
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'hardware'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'hardware')}
					>
						<HardDrivesIcon size={13} />
						<span>Hardware</span>
					</button>
					<button
						type="button"
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'nix'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'nix')}
					>
						<CodeIcon size={13} />
						<span>Custom Nix</span>
					</button>
					<button
						type="button"
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'generations'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'generations')}
					>
						<ClockCounterClockwiseIcon size={13} />
						<span>Generations</span>
					</button>
				</nav>

				<div class="flex-1">
					{#if activeTab === 'policy'}
						<PolicyEditor
							targetType="node"
							policy={draftPolicy}
							inheritedPolicy={effectiveParentPolicy}
							orgPolicy={org?.policy}
							groupId={draftGroupId}
							groups={allGroups}
							onPolicyChange={(next) => (draftPolicy = next)}
							onGroupChange={(gid) => void handleGroupChange(gid)}
							onOpenPackageSearch={() => (showPkgSearch = true)}
						/>
					{:else if activeTab === 'nix'}
						<RawNixEditor
							customNix={draftCustomNix}
							onCustomNixChange={(next) => (draftCustomNix = next)}
							inheritedOrgCustomNix={org?.custom_nix}
							inheritedCustomNix={group?.custom_nix}
						/>
					{:else if activeTab === 'secrets'}
						<SecretsVault
							scopeType="node"
							scopeId={nodeId}
							inheritedGroupId={draftGroupId}
							includeOrgInherited={true}
						/>
					{:else if activeTab === 'generations'}
						<GenerationsTimeline
							targetType="node"
							targetId={nodeId}
							currentStorePath={node.current_store_path || node.telemetry.active_generation}
							desiredStorePath={node.desired_store_path}
							{generations}
							onRefresh={refreshGenerations}
							onOpenLogs={(id) => (activeLogGenId = id)}
						/>
					{:else if activeTab === 'hardware'}
						<div class="px-5 pt-5">
							<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
								<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-4 py-2">
									<h2 class="text-xs font-semibold text-[#eaf0f6]">Hardware profile</h2>
									<span class="font-mono text-[11px] text-[#8392a5]">{node.hardware.arch}</span>
								</div>
								<div class="grid grid-cols-2 gap-x-8 gap-y-4 p-4 text-xs sm:grid-cols-3">
									<div>
										<div class="text-[11px] text-[#8392a5]">Architecture</div>
										<div class="mt-0.5 font-mono text-[#eaf0f6]">{node.hardware.arch}</div>
									</div>
									<div>
										<div class="text-[11px] text-[#8392a5]">CPU</div>
										<div class="mt-0.5 font-mono text-[#eaf0f6]">{node.hardware.cpu_model || '-'} ({node.hardware.cpu_cores}c)</div>
									</div>
									<div>
										<div class="text-[11px] text-[#8392a5]">Memory</div>
										<div class="mt-0.5 font-mono text-[#eaf0f6]">{node.hardware.total_ram_mb} MB</div>
									</div>
									<div>
										<div class="text-[11px] text-[#8392a5]">OS</div>
										<div class="mt-0.5 font-mono text-[#eaf0f6]">{node.hardware.os_version}</div>
									</div>
									<div class="col-span-2">
										<div class="text-[11px] text-[#8392a5]">Ed25519 public key</div>
										<div class="mt-1 break-all rounded-[3px] border border-[#202938] bg-[#080a0e] px-2.5 py-1.5 font-mono text-[11px] text-[#c2cedb]">
											{node.public_key}
										</div>
									</div>
								</div>
							</section>
						</div>

						<RawNixEditor
							hardwareNix={draftHardwareNix}
							onHardwareNixChange={(next) => (draftHardwareNix = next)}
						/>
					{/if}
				</div>
			</div>

			<aside class="hidden bg-[#0c1016] xl:block">
				<GenerationsTimeline
					targetType="node"
					targetId={nodeId}
					variant="rail"
					currentStorePath={node.current_store_path || node.telemetry.active_generation}
					desiredStorePath={node.desired_store_path}
					{generations}
					onRefresh={refreshGenerations}
					onOpenLogs={(id) => (activeLogGenId = id)}
				/>
			</aside>
		</div>

		<PackageSearchModal
			open={showPkgSearch}
			selectedApps={draftPolicy.apps ?? []}
			selectedFlatpaks={draftPolicy.flatpaks ?? []}
			inheritedApps={effectiveParentPolicy.apps ?? []}
			inheritedFlatpaks={effectiveParentPolicy.flatpaks ?? []}
			channel={effectiveChannel}
			onAddApp={addApp}
			onRemoveApp={removeApp}
			onAddFlatpak={addFlatpak}
			onRemoveFlatpak={removeFlatpak}
			onClose={() => (showPkgSearch = false)}
		/>

		<DryRunDrawer
			open={showDryRun}
			targetType="node"
			targetId={nodeId}
			targetName={node.hostname}
			{savedPolicy}
			{draftPolicy}
			{savedCustomNix}
			{draftCustomNix}
			{savedHardwareNix}
			{draftHardwareNix}
			affectedNodes={[node]}
			onClose={() => (showDryRun = false)}
			onExecuteBuild={handleExecuteBuild}
		/>

		<LogStreamDrawer
			generationId={activeLogGenId}
			onClose={() => (activeLogGenId = null)}
			onGenerationDone={() => void refreshGenerations()}
		/>
	{/if}
</div>
