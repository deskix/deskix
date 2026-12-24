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
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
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
		activeTab = 'generations';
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

<div class="space-y-5">
	{#if loading}
		<div class="py-12 text-center text-xs text-muted-foreground">Loading…</div>
	{:else if !node}
		<div class="border border-destructive/40 px-4 py-3 text-xs text-destructive">
			{errorMsg ?? 'Node not found.'}
		</div>
	{:else}
		{@const ramPct = pct(node.telemetry.ram_used_mb, node.telemetry.ram_total_mb)}
		{@const diskPct = pct(node.telemetry.disk_used_gb, node.telemetry.disk_total_gb)}
		<div class="space-y-3 border-b pb-4">
			<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
				<div class="space-y-1">
					<div class="flex items-center gap-2 text-xs text-muted-foreground">
						<a href="/" class="hover:text-foreground hover:underline">Fleet</a>
						<span>/</span>
						<span class="inline-flex items-center gap-1.5 text-foreground">
							<span
								class="h-2 w-2 rounded-full {node.status === 'online'
									? 'bg-emerald-500'
									: 'bg-neutral-600'}"
							></span>
							{node.hostname}
							<span
								class="text-[10px] {node.status === 'online'
									? 'text-emerald-500'
									: 'text-neutral-500'}"
							>
								{node.status}
							</span>
						</span>
						{#if isDirty}
							<span class="border border-amber-500/40 px-1.5 py-0 text-[10px] text-amber-400">
								unsaved
							</span>
						{/if}
					</div>
					<div class="font-mono text-[11px] text-muted-foreground">
						<a href="/groups/{node.group_id}" class="hover:text-foreground hover:underline">
							{node.group_id}
						</a>
						/ {node.hardware.os_version} / {formatUptime(node.telemetry.uptime_secs)}
					</div>
				</div>

				<div class="flex flex-wrap items-center gap-2">
					<Button
						variant="outline"
						size="sm"
						disabled={rollingBack}
						onclick={handleRollback}
					>
						Rollback
					</Button>
					<Button
						variant="outline"
						size="sm"
						disabled={saving || !isDirty}
						onclick={handleSave}
					>
						{saving ? 'Saving…' : 'Save'}
					</Button>
					<Button variant="outline" size="sm" onclick={() => (showDryRun = true)}>
						Dry Run
					</Button>
					<Button size="sm" onclick={() => (showDryRun = true)}>
						Build
					</Button>
				</div>
			</div>

			<div class="flex flex-wrap items-center gap-4 border bg-[#050505] px-3 py-2 font-mono text-[11px]">
				<span>
					<span class="text-muted-foreground">CPU</span>
					<span class={node.telemetry.cpu_percent >= 85 ? 'text-amber-500' : ''}>
						{node.telemetry.cpu_percent.toFixed(1)}%
					</span>
				</span>
				<span>
					<span class="text-muted-foreground">RAM</span>
					<span class={ramPct >= 85 ? 'text-amber-500' : ''}>
						{node.telemetry.ram_used_mb}/{node.telemetry.ram_total_mb}MB
					</span>
				</span>
				<span>
					<span class="text-muted-foreground">DISK</span>
					<span class={diskPct >= 85 ? 'text-red-500' : ''}>
						{node.telemetry.disk_used_gb.toFixed(1)}/{node.telemetry.disk_total_gb.toFixed(1)}GB
					</span>
				</span>
				<span class="truncate" title={node.current_store_path}>
					<span class="text-muted-foreground">ACTIVE</span>
					{shortGen(node.current_store_path || node.telemetry.active_generation)}
				</span>
				{#if node.desired_store_path && node.desired_store_path !== node.current_store_path}
					<span class="text-amber-400" title={node.desired_store_path}>
						TARGET {shortGen(node.desired_store_path)}
					</span>
				{/if}
			</div>
		</div>

		{#if errorMsg}
			<div class="border border-destructive/40 px-3 py-2 text-xs text-destructive">
				{errorMsg}
			</div>
		{/if}
		{#if noticeMsg}
			<div class="flex items-center justify-between gap-3 border border-emerald-500/40 px-3 py-2 text-xs text-emerald-500">
				<span>{noticeMsg}</span>
				<button
					type="button"
					aria-label="Dismiss"
					class="text-emerald-500/70 hover:text-emerald-400"
					onclick={clearNotice}
				>
					×
				</button>
			</div>
		{/if}

		<div class="flex items-center gap-1 border-b">
			{#each [
				{ id: 'policy', label: 'Settings' },
				{ id: 'secrets', label: 'Secrets' },
				{ id: 'generations', label: 'Generations' },
				{ id: 'hardware', label: 'Hardware' },
				{ id: 'nix', label: 'Custom Nix' }
			] as tab (tab.id)}
				<button
					type="button"
					class="border-b-2 px-3 py-2 text-xs transition-colors {activeTab === tab.id
						? 'border-foreground text-foreground'
						: 'border-transparent text-muted-foreground hover:text-foreground'}"
					onclick={() => (activeTab = tab.id as typeof activeTab)}
				>
					{tab.label}
				</button>
			{/each}
		</div>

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
			<div class="space-y-4">
				<Card.Root class="shadow-none">
					<Card.Header class="border-b pb-3">
						<Card.Title class="text-sm">Hardware Summary</Card.Title>
					</Card.Header>
					<Card.Content class="grid grid-cols-2 gap-x-6 gap-y-2 pt-4 text-xs sm:grid-cols-3">
						<div>
							<div class="text-[10px] uppercase text-muted-foreground">Arch</div>
							<div class="font-mono">{node.hardware.arch}</div>
						</div>
						<div>
							<div class="text-[10px] uppercase text-muted-foreground">CPU</div>
							<div class="font-mono">{node.hardware.cpu_model || '-'} ({node.hardware.cpu_cores}c)</div>
						</div>
						<div>
							<div class="text-[10px] uppercase text-muted-foreground">Memory</div>
							<div class="font-mono">{node.hardware.total_ram_mb} MB</div>
						</div>
						<div>
							<div class="text-[10px] uppercase text-muted-foreground">OS</div>
							<div class="font-mono">{node.hardware.os_version}</div>
						</div>
						<div class="col-span-2">
							<div class="text-[10px] uppercase text-muted-foreground">Ed25519 Public Key</div>
							<div class="break-all font-mono text-neutral-300">{node.public_key}</div>
						</div>
					</Card.Content>
				</Card.Root>

				<RawNixEditor
					hardwareNix={draftHardwareNix}
					onHardwareNixChange={(next) => (draftHardwareNix = next)}
				/>
			</div>
		{/if}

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
