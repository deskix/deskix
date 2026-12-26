<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import {
		createBuild,
		getGroup,
		getOrg,
		listGenerations,
		listNodes,
		updateGroupPolicy
	} from '#lib/api.js';
	import DryRunDrawer from '#lib/components/DryRunDrawer.svelte';
	import GenerationsTimeline from '#lib/components/GenerationsTimeline.svelte';
	import LogStreamDrawer from '#lib/components/LogStreamDrawer.svelte';
	import MeterBar from '#lib/components/MeterBar.svelte';
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import CaretRightIcon from 'phosphor-svelte/lib/CaretRightIcon';
	import ClockCounterClockwiseIcon from 'phosphor-svelte/lib/ClockCounterClockwiseIcon';
	import CodeIcon from 'phosphor-svelte/lib/CodeIcon';
	import DesktopIcon from 'phosphor-svelte/lib/DesktopIcon';
	import KeyIcon from 'phosphor-svelte/lib/KeyIcon';
	import SlidersHorizontalIcon from 'phosphor-svelte/lib/SlidersHorizontalIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import { cleanPolicyForSave, clonePolicy, formatUptime, pct, shortGen } from '#lib/policy.js';
	import type { GenerationView, GroupView, NodeView, OrgSettingsView, Policy } from '#lib/types.js';

	const groupId = $derived(page.params.id ?? '');

	let org = $state<OrgSettingsView | null>(null);
	let group = $state<GroupView | null>(null);
	let groupNodes = $state<NodeView[]>([]);
	let generations = $state<GenerationView[]>([]);
	let activeTab = $state<'policy' | 'nix' | 'secrets' | 'generations' | 'nodes'>('policy');

	let savedPolicy = $state<Policy>({});
	let draftPolicy = $state<Policy>({});
	let savedCustomNix = $state('');
	let draftCustomNix = $state('');
	let savedChannel = $state('');
	let draftChannel = $state('');

	const effectiveChannel = $derived(draftChannel || org?.channel || 'nixos-26.05');

	let loading = $state(true);
	let saving = $state(false);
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
			savedChannel !== draftChannel
	);

	async function loadAll(syncDraft: boolean) {
		if (!groupId) return;
		try {
			const [o, g, allNodes, gens] = await Promise.all([
				getOrg().catch(() => null),
				getGroup(groupId),
				listNodes(),
				listGenerations('group', groupId)
			]);
			org = o;
			group = g;
			groupNodes = allNodes.filter((n) => n.group_id === groupId);
			generations = gens;
			if (syncDraft) {
				savedPolicy = clonePolicy(g.policy);
				draftPolicy = clonePolicy(g.policy);
				savedCustomNix = g.custom_nix ?? '';
				draftCustomNix = g.custom_nix ?? '';
				savedChannel = g.channel ?? '';
				draftChannel = g.channel ?? '';
			}
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load group';
		} finally {
			loading = false;
		}
	}

	async function refreshGenerations() {
		if (!groupId) return;
		generations = await listGenerations('group', groupId);
	}

	async function handleSave(): Promise<boolean> {
		if (!groupId) return false;
		saving = true;
		errorMsg = null;
		clearNotice();
		try {
			const cleaned = cleanPolicyForSave(draftPolicy);
			await updateGroupPolicy(groupId, {
				policy: cleaned,
				custom_nix: draftCustomNix,
				channel: draftChannel
			});
			savedPolicy = clonePolicy(cleaned);
			draftPolicy = clonePolicy(cleaned);
			savedCustomNix = draftCustomNix;
			savedChannel = draftChannel;
			showNotice('Saved');
			return true;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'save failed';
			return false;
		} finally {
			saving = false;
		}
	}

	async function handleExecuteBuild(opts: {
		label: string;
		deploy: boolean;
		canaryNodeIds?: string[];
	}) {
		if (isDirty) {
			const ok = await handleSave();
			if (!ok) throw new Error(errorMsg ?? 'save failed');
		}
		const gen = await createBuild({
			target_type: 'group',
			target_id: groupId,
			label: opts.label || undefined,
			deploy: opts.deploy,
			canary_node_ids: opts.canaryNodeIds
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

	async function pollGroupStatus() {
		if (!groupId || !group) return;
		try {
			const allNodes = await listNodes();
			groupNodes = allNodes.filter((n) => n.group_id === groupId);
			const hasInFlightGen = generations.some(
				(g) => g.status === 'building' || g.status === 'ready'
			);
			if (hasInFlightGen || activeTab === 'generations') {
				await refreshGenerations();
			}
		} catch {
			// ignore transient poll failures
		}
	}

	$effect(() => {
		const id = groupId;
		if (id && id !== lastLoadedId) {
			lastLoadedId = id;
			loading = true;
			void loadAll(true);
		}
	});

	onMount(() => {
		const timer = setInterval(() => void pollGroupStatus(), 3000);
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
	{:else if !group}
		<div class="border-b border-[#55252b] bg-[#241215] px-5 py-4 text-xs text-[#df5a5a]">
			{errorMsg ?? 'Group not found.'}
		</div>
	{:else}
		{@const onlineCount = groupNodes.filter((n) => n.status === 'online').length}
		<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a]/70 px-5 py-2.5">
			<div class="flex flex-wrap items-center gap-2.5">
				<h1 class="font-sans text-sm font-semibold text-[#eaf0f6]">
					{group.name}
				</h1>
				<span class="rounded-[3px] border border-[#202938] bg-[#141923] px-1.5 py-0 font-mono text-[10px] text-[#8392a5]">
					{group.id}
				</span>
				{#if isDirty}
					<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
						Unsaved
					</span>
				{/if}
			</div>

			<div class="flex flex-wrap items-center gap-2">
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

		<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a] px-5 py-2 text-xs">
			<div class="flex flex-wrap items-center gap-2">
				<a
					href="/org"
					class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#141923] px-2 py-0.5 text-[11px] text-[#c2cedb] hover:border-[#5277c3] hover:text-[#eaf0f6]"
				>
					<span class="h-1.5 w-1.5 rounded-full bg-[#5277c3]"></span>
					<span>{org?.name || 'Organization'}</span>
					<span class="font-mono text-[#8392a5]">({org?.channel || 'nixos-26.05'})</span>
				</a>
				<CaretRightIcon size={12} class="text-[#556477]" />
				<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#132338] px-2 py-0.5 font-mono text-[11px] text-[#7ebae4]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					<span>{draftChannel ? effectiveChannel : `inherit (${effectiveChannel})`}</span>
				</span>
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<span class="font-mono text-[11px] text-[#8392a5]">
					<span class={onlineCount > 0 ? 'text-[#38b27a]' : 'text-[#8392a5]'}>{onlineCount}/{groupNodes.length}</span> online
				</span>
				{#if groupNodes.length > 0}
					<div class="hidden flex-wrap items-center gap-1 lg:flex">
						{#each groupNodes.slice(0, 4) as n (n.id)}
							<a
								href="/nodes/{n.id}"
								class="inline-flex items-center gap-1 rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0.5 font-mono text-[10px] text-[#c2cedb] hover:border-[#2a4a73] hover:text-[#7ebae4]"
							>
								<span class="h-1.5 w-1.5 rounded-full {n.status === 'online' ? 'bg-[#38b27a]' : 'bg-[#4c5b6e]'}"></span>
								<span>{n.hostname}</span>
							</a>
						{/each}
						{#if groupNodes.length > 4}
							<span class="font-mono text-[10px] text-[#556477]">+{groupNodes.length - 4}</span>
						{/if}
					</div>
				{/if}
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
						class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'nodes'
							? 'border-[#7ebae4] text-[#eaf0f6]'
							: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
						onclick={() => (activeTab = 'nodes')}
					>
						<DesktopIcon size={13} />
						<span>Nodes ({groupNodes.length})</span>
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
							targetType="group"
							policy={draftPolicy}
							inheritedPolicy={org?.policy}
							orgChannel={org?.channel || 'nixos-26.05'}
							channel={draftChannel}
							onPolicyChange={(next) => (draftPolicy = next)}
							onChannelChange={(ch) => (draftChannel = ch)}
							onOpenPackageSearch={() => (showPkgSearch = true)}
						/>
					{:else if activeTab === 'nix'}
						<RawNixEditor
							customNix={draftCustomNix}
							inheritedOrgCustomNix={org?.custom_nix}
							onCustomNixChange={(next) => (draftCustomNix = next)}
						/>
					{:else if activeTab === 'secrets'}
						<SecretsVault scopeType="group" scopeId={groupId} includeOrgInherited={true} />
					{:else if activeTab === 'generations'}
						<GenerationsTimeline
							targetType="group"
							targetId={groupId}
							{groupNodes}
							{generations}
							onRefresh={refreshGenerations}
							onOpenLogs={(id) => (activeLogGenId = id)}
						/>
					{:else if activeTab === 'nodes'}
						<div class="p-5">
							{#if groupNodes.length === 0}
								<div class="rounded-[4px] border border-dashed border-[#2c394d] bg-[#0f131a] py-16 text-center text-xs text-[#8392a5]">
									No nodes assigned to this group
								</div>
							{:else}
								<div class="overflow-x-auto rounded-[4px] border border-[#202938] bg-[#141923]">
									<Table.Root>
										<Table.Header class="border-b border-[#202938] bg-[#0f131a]">
											<Table.Row class="hover:bg-transparent">
												<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#8392a5]">Node</Table.Head>
												<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Closure</Table.Head>
												<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Resources</Table.Head>
												<Table.Head class="h-9 px-4 text-right"></Table.Head>
											</Table.Row>
										</Table.Header>
										<Table.Body>
											{#each groupNodes as n (n.id)}
												{@const cpuPct = Math.min(100, Math.round(n.telemetry.cpu_percent))}
												{@const ramPct = pct(n.telemetry.ram_used_mb, n.telemetry.ram_total_mb)}
												{@const diskPct = pct(n.telemetry.disk_used_gb, n.telemetry.disk_total_gb)}
												{@const activeGen = n.current_store_path || n.telemetry.active_generation}
												<Table.Row class="border-b border-[#202938] last:border-b-0 hover:bg-[#1a212e]">
													<Table.Cell class="px-4 py-3">
														<div class="flex items-center gap-2">
															<span class="h-2 w-2 rounded-full {n.status === 'online' ? 'bg-[#38b27a]' : 'bg-[#4c5b6e]'}"></span>
															<a href="/nodes/{n.id}" class="font-mono text-xs font-medium text-[#eaf0f6] hover:text-[#7ebae4]">
																{n.hostname}
															</a>
															<span class="text-[10px] {n.status === 'online' ? 'text-[#38b27a]' : 'text-[#8392a5]'}">{n.status}</span>
														</div>
														<div class="mt-0.5 pl-4 font-mono text-[10px] text-[#556477]">
															{n.hardware.os_version} / up {formatUptime(n.telemetry.uptime_secs)}
														</div>
													</Table.Cell>
													<Table.Cell class="py-3">
														<code class="rounded-[3px] border border-[#202938] bg-[#080a0e] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]" title={activeGen}>
															{shortGen(activeGen)}
														</code>
													</Table.Cell>
													<Table.Cell class="py-3">
														<div class="flex items-center gap-3 font-mono text-[10px]">
															<div class="space-y-1">
																<span class="text-[#556477]">CPU {cpuPct}%</span>
																<MeterBar percent={cpuPct} widthClass="w-11" />
															</div>
															<div class="space-y-1">
																<span class="text-[#556477]">RAM {ramPct}%</span>
																<MeterBar percent={ramPct} widthClass="w-11" />
															</div>
															<div class="space-y-1">
																<span class="text-[#556477]">DSK {diskPct}%</span>
																<MeterBar percent={diskPct} warnAt={75} dangerAt={85} widthClass="w-11" />
															</div>
														</div>
													</Table.Cell>
													<Table.Cell class="px-4 py-3 text-right">
														<Button href="/nodes/{n.id}" variant="outline" size="xs">
															Open
														</Button>
													</Table.Cell>
												</Table.Row>
											{/each}
										</Table.Body>
									</Table.Root>
								</div>
							{/if}
						</div>
					{/if}
				</div>
			</div>

			<aside class="hidden bg-[#0c1016] xl:block">
				<GenerationsTimeline
					targetType="group"
					targetId={groupId}
					variant="rail"
					{groupNodes}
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
			inheritedApps={org?.policy.apps ?? []}
			inheritedFlatpaks={org?.policy.flatpaks ?? []}
			channel={effectiveChannel}
			onAddApp={addApp}
			onRemoveApp={removeApp}
			onAddFlatpak={addFlatpak}
			onRemoveFlatpak={removeFlatpak}
			onClose={() => (showPkgSearch = false)}
		/>

		<DryRunDrawer
			open={showDryRun}
			targetType="group"
			targetId={groupId}
			targetName={group.name}
			{savedPolicy}
			{draftPolicy}
			{savedCustomNix}
			{draftCustomNix}
			{savedChannel}
			{draftChannel}
			affectedNodes={groupNodes}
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
