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
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { cleanPolicyForSave, clonePolicy, shortGen } from '#lib/policy.js';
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

<div class="space-y-5">
	{#if loading}
		<div class="py-12 text-center text-xs text-muted-foreground">Loading…</div>
	{:else if !group}
		<div class="border border-destructive/40 px-4 py-3 text-xs text-destructive">
			{errorMsg ?? 'Group not found.'}
		</div>
	{:else}
		<div class="flex flex-col gap-3 border-b pb-4 sm:flex-row sm:items-center sm:justify-between">
			<div class="space-y-1">
				<div class="flex items-center gap-2 text-xs text-muted-foreground">
					<a href="/groups" class="hover:text-foreground hover:underline">Groups</a>
					<span>/</span>
					<span class="text-foreground">{group.name}</span>
					{#if isDirty}
						<span class="border border-amber-500/40 px-1.5 py-0 text-[10px] text-amber-400">
							unsaved
						</span>
					{/if}
				</div>
				<div class="font-mono text-[11px] text-muted-foreground">
					{group.id} / {draftChannel ? effectiveChannel : `inherit (${effectiveChannel})`} / {groupNodes.length}
					{groupNodes.length === 1 ? 'node' : 'nodes'}
				</div>
			</div>

			<div class="flex flex-wrap items-center gap-2">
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
				{ id: 'nodes', label: `Nodes (${groupNodes.length})` },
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
			<Card.Root class="shadow-none">
				<Card.Content class="p-0">
					{#if groupNodes.length === 0}
						<div class="py-10 text-center text-xs text-muted-foreground">
							No nodes assigned to this group.
						</div>
					{:else}
						<Table.Root>
							<Table.Header>
								<Table.Row>
									<Table.Head>Node</Table.Head>
									<Table.Head>Status</Table.Head>
									<Table.Head>Generation</Table.Head>
									<Table.Head class="text-right"></Table.Head>
								</Table.Row>
							</Table.Header>
							<Table.Body>
								{#each groupNodes as n (n.id)}
									<Table.Row>
										<Table.Cell class="font-medium">
											<a href="/nodes/{n.id}" class="hover:underline">{n.hostname}</a>
										</Table.Cell>
										<Table.Cell>
											<span class="inline-flex items-center gap-1.5 text-xs">
												<span
													class="h-1.5 w-1.5 rounded-full {n.status === 'online'
														? 'bg-emerald-500'
														: 'bg-neutral-600'}"
												></span>
												<span
													class={n.status === 'online'
														? 'text-emerald-500'
														: 'text-neutral-500'}
												>
													{n.status}
												</span>
											</span>
										</Table.Cell>
										<Table.Cell>
											<code class="border bg-black px-1.5 py-0.5 font-mono text-[11px]">
												{shortGen(n.telemetry.active_generation)}
											</code>
										</Table.Cell>
										<Table.Cell class="text-right">
											<Button href="/nodes/{n.id}" variant="outline" size="xs">
												Configure
											</Button>
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					{/if}
				</Card.Content>
			</Card.Root>
		{/if}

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
