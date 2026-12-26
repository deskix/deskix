<script lang="ts">
	import { onMount } from 'svelte';
	import {
		approveBinding,
		deleteNode,
		getOrg,
		listBindings,
		listGroups,
		listNodes,
		rejectBinding,
		rollbackNode
	} from '#lib/api.js';
	import FleetTopology from '#lib/components/FleetTopology.svelte';
	import MeterBar from '#lib/components/MeterBar.svelte';
	import Sparkline from '#lib/components/Sparkline.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { headerState } from '#lib/header.svelte.js';
	import ArrowCounterClockwiseIcon from 'phosphor-svelte/lib/ArrowCounterClockwiseIcon';
	import ArrowSquareOutIcon from 'phosphor-svelte/lib/ArrowSquareOutIcon';
	import MagnifyingGlassIcon from 'phosphor-svelte/lib/MagnifyingGlassIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import { formatBindCode, formatUptime, pct, shortGen } from '#lib/policy.js';
	import type { GroupView, NodeView, OrgSettingsView, PendingBindingView } from '#lib/types.js';

	const HISTORY_LIMIT = 24;
	const headerOwner = Symbol('fleet-header');

	let org = $state<OrgSettingsView | null>(null);
	let nodes = $state<NodeView[]>([]);
	let bindings = $state<PendingBindingView[]>([]);
	let groups = $state<GroupView[]>([]);
	let selectedGroupByBind = $state<Record<string, string>>({});
	let busyIds = $state<Record<string, boolean>>({});
	let telemetryHistory = $state<Record<string, { cpu: number[]; ram: number[] }>>({});
	let selectedNodeId = $state<string | null>(null);
	let inspectorBusy = $state(false);
	let inspectorNotice = $state<string | null>(null);
	let filterQuery = $state('');
	let filterEl = $state<HTMLInputElement | null>(null);
	let errorMsg = $state<string | null>(null);

	const onlineCount = $derived(nodes.filter((n) => n.status === 'online').length);
	const syncingCount = $derived(
		nodes.filter(
			(n) => Boolean(n.desired_store_path) && n.desired_store_path !== n.current_store_path
		).length
	);
	const syncedCount = $derived(
		nodes.filter((n) => {
			const active = n.current_store_path || n.telemetry.active_generation;
			const managed = Boolean(active) && active !== 'unmanaged';
			const matchesDesired = !n.desired_store_path || n.desired_store_path === n.current_store_path;
			return managed && matchesDesired;
		}).length
	);
	const convergencePct = $derived(
		nodes.length > 0 ? Math.round((syncedCount / nodes.length) * 100) : 0
	);

	const selectedNode = $derived(
		selectedNodeId ? (nodes.find((n) => n.id === selectedNodeId) ?? null) : null
	);

	const filteredNodes = $derived.by(() => {
		const q = filterQuery.trim().toLowerCase();
		if (!q) return nodes;
		return nodes.filter(
			(n) =>
				n.hostname.toLowerCase().includes(q) ||
				n.group_id.toLowerCase().includes(q) ||
				n.status.toLowerCase().includes(q)
		);
	});

	async function refreshAll() {
		try {
			const [nList, bList, gList, oData] = await Promise.all([
				listNodes(),
				listBindings(),
				listGroups(),
				getOrg().catch(() => null)
			]);
			nodes = nList;
			bindings = bList;
			groups = gList;
			if (oData) org = oData;

			const nextHistory: Record<string, { cpu: number[]; ram: number[] }> = { ...telemetryHistory };
			for (const n of nList) {
				const prev = nextHistory[n.id] ?? { cpu: [], ram: [] };
				const cpuVal = Math.min(100, Math.round(n.telemetry.cpu_percent));
				const ramVal = pct(n.telemetry.ram_used_mb, n.telemetry.ram_total_mb);
				nextHistory[n.id] = {
					cpu: [...prev.cpu, cpuVal].slice(-HISTORY_LIMIT),
					ram: [...prev.ram, ramVal].slice(-HISTORY_LIMIT)
				};
			}
			telemetryHistory = nextHistory;

			if (selectedNodeId && !nList.some((n) => n.id === selectedNodeId)) {
				selectedNodeId = null;
			}

			for (const b of bList) {
				if (!selectedGroupByBind[b.id]) {
					selectedGroupByBind[b.id] = 'default';
				}
			}
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load fleet';
		}
	}

	async function handleInspectorRollback(node: NodeView) {
		inspectorBusy = true;
		inspectorNotice = null;
		try {
			const res = await rollbackNode(node.id);
			inspectorNotice = `Rollback queued -> ${shortGen(res.store_path)}`;
			await refreshAll();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'rollback failed';
		} finally {
			inspectorBusy = false;
		}
	}

	function selectNode(nodeId: string) {
		inspectorNotice = null;
		selectedNodeId = selectedNodeId === nodeId ? null : nodeId;
	}

	async function handleApprove(bindingId: string) {
		busyIds[bindingId] = true;
		try {
			const groupId = selectedGroupByBind[bindingId] || 'default';
			await approveBinding(bindingId, groupId);
			await refreshAll();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'approve failed';
		} finally {
			busyIds[bindingId] = false;
		}
	}

	async function handleReject(bindingId: string) {
		busyIds[bindingId] = true;
		try {
			await rejectBinding(bindingId);
			await refreshAll();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'reject failed';
		} finally {
			busyIds[bindingId] = false;
		}
	}

	async function handleUnbind(node: NodeView) {
		if (!confirm(`Unbind and revoke "${node.hostname}"? Its service will disconnect, wipe RAM secrets, and block this key from re-binding.`)) return;
		busyIds[node.id] = true;
		try {
			await deleteNode(node.id);
			await refreshAll();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'unbind failed';
		} finally {
			busyIds[node.id] = false;
		}
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.metaKey || e.ctrlKey || e.altKey) return;
		const el = e.target as HTMLElement | null;
		if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) {
			return;
		}
		if (e.key === '/') {
			e.preventDefault();
			filterEl?.focus();
		}
	}

	$effect(() => {
		headerState.set(headerOwner, {
			crumbs: [{ label: 'Fleet', href: '/' }],
			metrics: fleetMetrics,
			actions: fleetActions
		});
	});

	onMount(() => {
		void refreshAll();
		const timer = setInterval(() => void refreshAll(), 2000);
		return () => {
			clearInterval(timer);
			headerState.clear(headerOwner);
		};
	});
</script>

{#snippet fleetMetrics()}
	<div class="flex items-center gap-3 text-[11px] text-[#7d8794]">
		<span class="inline-flex items-center gap-1.5 whitespace-nowrap">
			<span class="h-1.5 w-1.5 rounded-full {onlineCount > 0 ? 'bg-[#34b87a]' : 'bg-[#4d5663]'}"></span>
			<span>Online</span>
			<span class="font-mono text-[#edf1f5]">{onlineCount}/{nodes.length}</span>
		</span>
		<span class="h-3 w-px bg-[#22262d]" aria-hidden="true"></span>
		<span class="inline-flex items-center gap-1.5 whitespace-nowrap">
			<span>Converged</span>
			<span class="font-mono {nodes.length > 0 && convergencePct === 100 ? 'text-[#34b87a]' : 'text-[#edf1f5]'}">
				{convergencePct}%
			</span>
		</span>
		{#if syncingCount > 0}
			<span class="h-3 w-px bg-[#22262d]" aria-hidden="true"></span>
			<span class="inline-flex items-center gap-1.5 whitespace-nowrap text-[#e0a038]">
				<span>Switching</span>
				<span class="font-mono">{syncingCount}</span>
			</span>
		{/if}
		{#if bindings.length > 0}
			<span class="h-3 w-px bg-[#22262d]" aria-hidden="true"></span>
			<span class="inline-flex items-center gap-1.5 whitespace-nowrap text-[#e0a038]">
				<span>Bind queue</span>
				<span class="font-mono">{bindings.length}</span>
			</span>
		{/if}
	</div>
{/snippet}

{#snippet fleetActions()}
	<div class="relative">
		<MagnifyingGlassIcon size={13} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-[#515a66]" />
		<input
			bind:this={filterEl}
			type="text"
			bind:value={filterQuery}
			placeholder="Filter nodes... (/)"
			class="h-7 w-40 rounded-[2px] border border-[#323944] bg-[#060708] pr-2.5 pl-8 font-mono text-[11px] text-[#edf1f5] outline-none placeholder:font-sans placeholder:text-[#515a66] focus:border-[#7ebae4] sm:w-52"
		/>
	</div>
{/snippet}

<svelte:window onkeydown={onKeydown} />

<div class="flex min-w-0 flex-1 flex-col">
	{#if errorMsg}
		<div class="border-b border-[#522328] bg-[#1f1012] px-5 py-2 text-xs text-[#e05858]">
			{errorMsg}
		</div>
	{/if}

	<div class="flex-1 space-y-4 p-5">
		{#if bindings.length > 0}
			<section class="instrument-frame instrument-active rounded-[3px] border border-[#4d3a1a] bg-[#15181c]">
				<div class="overflow-hidden rounded-[2px]">
					<div class="flex flex-wrap items-center justify-between gap-2 border-b border-[#4d3a1a] bg-[#1c160b] px-4 py-2 text-xs">
						<span class="inline-flex items-center gap-2 font-medium text-[#e0a038]">
							<span class="h-1.5 w-1.5 rounded-full bg-[#e0a038]"></span>
							Bind requests ({bindings.length})
						</span>
						<span class="text-[11px] text-[#7d8794]">Verify 6-digit code before approving</span>
					</div>

					<div class="divide-y divide-[#22262d]">
						{#each bindings as b (b.id)}
							<div class="flex flex-col justify-between gap-3 bg-[#15181c] px-4 py-3 sm:flex-row sm:items-center">
								<div class="flex flex-wrap items-center gap-4">
									<code class="rounded-[2px] border border-[#4d3a1a] bg-[#060708] px-3 py-1 font-mono text-base font-semibold tracking-[0.22em] text-[#e0a038]">
										{formatBindCode(b.bind_code)}
									</code>
									<div class="space-y-0.5">
										<div class="font-mono text-xs font-medium text-[#edf1f5]">{b.hostname}</div>
										<div class="font-mono text-[11px] text-[#7d8794]">
											{b.hardware.os_version} / {b.hardware.arch} / {b.hardware.cpu_cores}c / {Math.round(b.hardware.total_ram_mb / 1024)}G
										</div>
									</div>
								</div>

								<div class="flex flex-wrap items-center gap-2">
									<select
										bind:value={selectedGroupByBind[b.id]}
										class="h-7 rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
									>
										{#each groups as g (g.id)}
											<option value={g.id}>{g.name}</option>
										{/each}
									</select>
									<Button size="sm" disabled={busyIds[b.id]} onclick={() => handleApprove(b.id)}>
										Approve
									</Button>
									<Button size="sm" variant="outline" disabled={busyIds[b.id]} onclick={() => handleReject(b.id)}>
										Reject
									</Button>
								</div>
							</div>
						{/each}
					</div>
				</div>
			</section>
		{/if}

		<FleetTopology
			{org}
			{groups}
			{nodes}
			{selectedNodeId}
			onSelectNode={selectNode}
		/>

		{#if nodes.length === 0}
			<div class="rounded-[3px] border border-dashed border-[#323944] bg-[#101215] py-16 text-center">
				<div class="text-sm font-medium text-[#7d8794]">No nodes bound</div>
				<div class="mt-1 text-xs text-[#515a66]">
					Run <code class="font-mono text-[#7ebae4]">deskix bind &lt;server-url&gt;</code> on a NixOS host.
				</div>
			</div>
		{:else if filteredNodes.length === 0}
			<div class="rounded-[3px] border border-[#22262d] bg-[#15181c] py-14 text-center text-xs text-[#7d8794]">
				No nodes match "{filterQuery}".
			</div>
		{:else}
			<div class="grid items-start gap-4 {selectedNode ? 'lg:grid-cols-[minmax(0,1fr)_340px]' : ''}">
				<div class="min-w-0 overflow-x-auto rounded-[3px] border border-[#22262d] bg-[#15181c]">
					<Table.Root>
						<Table.Header class="border-b border-[#22262d] bg-[#101215]">
							<Table.Row class="hover:bg-transparent">
								<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#7d8794]">Node</Table.Head>
								<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Group</Table.Head>
								<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Closure state</Table.Head>
								{#if !selectedNode}
									<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Telemetry</Table.Head>
								{/if}
								<Table.Head class="h-9 px-4 text-right text-[11px] font-medium text-[#7d8794]">Actions</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each filteredNodes as node (node.id)}
								{@const cpuPct = Math.min(100, Math.round(node.telemetry.cpu_percent))}
								{@const ramPct = pct(node.telemetry.ram_used_mb, node.telemetry.ram_total_mb)}
								{@const diskPct = pct(node.telemetry.disk_used_gb, node.telemetry.disk_total_gb)}
								{@const activeGen = node.current_store_path || node.telemetry.active_generation}
								{@const isUnmanaged = !activeGen || activeGen === 'unmanaged'}
								{@const isSyncing =
									Boolean(node.desired_store_path) &&
									node.desired_store_path !== node.current_store_path}
								{@const isSelected = selectedNodeId === node.id}
								{@const cpuHist = telemetryHistory[node.id]?.cpu ?? [cpuPct]}
								<Table.Row
									onclick={() => selectNode(node.id)}
									class="cursor-pointer border-b border-[#22262d] border-l-2 last:border-b-0 {isSelected
										? 'border-l-[#7ebae4] bg-[#101b29] hover:bg-[#152438]'
										: 'border-l-transparent hover:bg-[#1b1f25]'}"
								>
									<Table.Cell class="px-4 py-3">
										<div class="flex items-start gap-2.5">
											<span
												class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full {isSyncing
													? 'bg-[#e0a038]'
													: node.status === 'online'
														? 'bg-[#34b87a]'
														: 'bg-[#4d5663]'}"
											></span>
											<div class="space-y-0.5">
												<div class="flex items-center gap-2">
													<a
														href="/nodes/{node.id}"
														onclick={(e) => e.stopPropagation()}
														class="font-mono text-xs font-medium text-[#edf1f5] hover:text-[#7ebae4]"
													>
														{node.hostname}
													</a>
													<span class="font-mono text-[10px] {node.status === 'online' ? 'text-[#34b87a]' : 'text-[#7d8794]'}">
														{node.status}
													</span>
												</div>
												<div class="font-mono text-[10px] text-[#515a66]">
													{node.hardware.os_version} / {node.hardware.cpu_cores}c / up {formatUptime(node.telemetry.uptime_secs)}
												</div>
											</div>
										</div>
									</Table.Cell>

									<Table.Cell class="py-3">
										<a
											href="/groups/{node.group_id}"
											onclick={(e) => e.stopPropagation()}
											class="rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4] hover:bg-[#152438]"
										>
											{node.group_id}
										</a>
									</Table.Cell>

									<Table.Cell class="py-3">
										<div class="flex flex-wrap items-center gap-1.5">
											{#if isSyncing}
												<span class="rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-1.5 py-0.5 text-[10px] font-medium text-[#e0a038]">
													Switching
												</span>
												<code
													title={activeGen}
													class="rounded-[2px] border border-[#22262d] bg-[#060708] px-1.5 py-0.5 font-mono text-[10px] text-[#7d8794]"
												>
													{shortGen(activeGen)}
												</code>
												<span class="font-mono text-[10px] text-[#e0a038]">-&gt;</span>
												<code
													title={node.desired_store_path}
													class="rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-1.5 py-0.5 font-mono text-[10px] text-[#e0a038]"
												>
													{shortGen(node.desired_store_path)}
												</code>
											{:else if isUnmanaged}
												<span class="rounded-[2px] border border-[#22262d] bg-[#101215] px-1.5 py-0.5 text-[10px] font-medium text-[#7d8794]">
													Unmanaged
												</span>
											{:else}
												<span class="rounded-[2px] border border-[#1c4532] bg-[#0c1c15] px-1.5 py-0.5 text-[10px] font-medium text-[#34b87a]">
													Synced
												</span>
												<code
													title={activeGen}
													class="rounded-[2px] border border-[#22262d] bg-[#060708] px-1.5 py-0.5 font-mono text-[10px] text-[#7ebae4]"
												>
													{shortGen(activeGen)}
												</code>
											{/if}
										</div>
									</Table.Cell>

									{#if !selectedNode}
										<Table.Cell class="py-3">
											<div class="flex items-center gap-4 font-mono text-[10px]">
												<div class="flex items-center gap-2">
													<Sparkline values={cpuHist} width={52} height={18} label="CPU" />
													<div class="w-8 text-right">
														<div class="text-[9px] text-[#515a66]">CPU</div>
														<div class={cpuPct >= 95 ? 'text-[#e05858]' : cpuPct >= 85 ? 'text-[#e0a038]' : 'text-[#bcc4ce]'}>{cpuPct}%</div>
													</div>
												</div>

												<div class="space-y-1">
													<div class="flex items-center justify-between gap-2">
														<span class="text-[#515a66]">RAM</span>
														<span class={ramPct >= 95 ? 'text-[#e05858]' : ramPct >= 85 ? 'text-[#e0a038]' : 'text-[#bcc4ce]'}>{ramPct}%</span>
													</div>
													<MeterBar percent={ramPct} warnAt={85} dangerAt={95} widthClass="w-11" />
												</div>

												<div class="space-y-1">
													<div class="flex items-center justify-between gap-2">
														<span class="text-[#515a66]">DSK</span>
														<span class={diskPct >= 85 ? 'text-[#e05858]' : diskPct >= 75 ? 'text-[#e0a038]' : 'text-[#bcc4ce]'}>{diskPct}%</span>
													</div>
													<MeterBar percent={diskPct} warnAt={75} dangerAt={85} widthClass="w-11" />
												</div>
											</div>
										</Table.Cell>
									{/if}

									<Table.Cell class="px-4 py-3 text-right whitespace-nowrap">
										<div class="flex items-center justify-end gap-1.5">
											<Button
												size="xs"
												variant={isSelected ? 'secondary' : 'outline'}
												onclick={(e: MouseEvent) => {
													e.stopPropagation();
													selectNode(node.id);
												}}
											>
												{isSelected ? 'Close' : 'Inspect'}
											</Button>
											<Button
												href="/nodes/{node.id}"
												size="xs"
												variant="ghost"
												onclick={(e: MouseEvent) => e.stopPropagation()}
											>
												Open
											</Button>
										</div>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				</div>

				{#if selectedNode}
					{@const sCpu = Math.min(100, Math.round(selectedNode.telemetry.cpu_percent))}
					{@const sRam = pct(selectedNode.telemetry.ram_used_mb, selectedNode.telemetry.ram_total_mb)}
					{@const sDisk = pct(selectedNode.telemetry.disk_used_gb, selectedNode.telemetry.disk_total_gb)}
					{@const sActive = selectedNode.current_store_path || selectedNode.telemetry.active_generation}
					{@const sSwitching =
						Boolean(selectedNode.desired_store_path) &&
						selectedNode.desired_store_path !== selectedNode.current_store_path}
					{@const sHist = telemetryHistory[selectedNode.id] ?? { cpu: [sCpu], ram: [sRam] }}
					<aside class="flex min-w-0 flex-col overflow-hidden rounded-[3px] border border-[#323944] bg-[#15181c]">
						<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-4 py-2.5">
							<div class="flex min-w-0 items-center gap-2">
								<span
									class="h-1.5 w-1.5 shrink-0 rounded-full {sSwitching
										? 'bg-[#e0a038]'
										: selectedNode.status === 'online'
											? 'bg-[#34b87a]'
											: 'bg-[#4d5663]'}"
								></span>
								<span class="truncate font-mono text-xs font-semibold text-[#edf1f5]">
									{selectedNode.hostname}
								</span>
							</div>
							<Button
								variant="ghost"
								size="icon-xs"
								onclick={() => (selectedNodeId = null)}
								aria-label="Close inspector"
							>
								<XIcon size={13} />
							</Button>
						</div>

						{#if inspectorNotice}
							<div class="border-b border-[#1c4532] bg-[#0c1c15] px-4 py-2 text-[11px] text-[#34b87a]">
								{inspectorNotice}
							</div>
						{/if}

						<div class="divide-y divide-[#22262d]">
							<div class="grid grid-cols-2 divide-x divide-[#22262d] bg-[#060708]">
								<div class="space-y-1.5 p-3">
									<div class="flex items-center justify-between text-[10px]">
										<span class="text-[#7d8794]">CPU</span>
										<span class="font-mono {sCpu >= 95 ? 'text-[#e05858]' : sCpu >= 85 ? 'text-[#e0a038]' : 'text-[#edf1f5]'}">
											{selectedNode.telemetry.cpu_percent.toFixed(1)}%
										</span>
									</div>
									<Sparkline values={sHist.cpu} width={132} height={26} label="CPU" />
								</div>

								<div class="space-y-1.5 p-3">
									<div class="flex items-center justify-between text-[10px]">
										<span class="text-[#7d8794]">RAM</span>
										<span class="font-mono {sRam >= 95 ? 'text-[#e05858]' : sRam >= 85 ? 'text-[#e0a038]' : 'text-[#edf1f5]'}">
											{sRam}%
										</span>
									</div>
									<Sparkline values={sHist.ram} width={132} height={26} label="RAM" />
								</div>
							</div>

							<div class="space-y-1.5 px-4 py-3">
								<div class="flex items-center justify-between text-[11px]">
									<span class="text-[#7d8794]">Disk</span>
									<span class="font-mono text-[#bcc4ce]">
										{selectedNode.telemetry.disk_used_gb.toFixed(1)}/{selectedNode.telemetry.disk_total_gb.toFixed(1)} GB ({sDisk}%)
									</span>
								</div>
								<MeterBar percent={sDisk} warnAt={75} dangerAt={85} widthClass="w-full" />
							</div>

							<dl class="divide-y divide-[#22262d] text-[11px]">
								<div class="flex items-center justify-between gap-2 px-4 py-2">
									<dt class="text-[#7d8794]">Group</dt>
									<dd>
										<a href="/groups/{selectedNode.group_id}" class="font-mono text-[#7ebae4] hover:underline">
											{selectedNode.group_id}
										</a>
									</dd>
								</div>
								<div class="flex items-center justify-between gap-2 px-4 py-2">
									<dt class="text-[#7d8794]">Running</dt>
									<dd class="truncate font-mono text-[#edf1f5]" title={sActive}>
										{shortGen(sActive)}
									</dd>
								</div>
								{#if sSwitching}
									<div class="flex items-center justify-between gap-2 px-4 py-2">
										<dt class="text-[#e0a038]">Desired</dt>
										<dd class="truncate font-mono text-[#e0a038]" title={selectedNode.desired_store_path}>
											{shortGen(selectedNode.desired_store_path)}
										</dd>
									</div>
								{/if}
								<div class="flex items-center justify-between gap-2 px-4 py-2">
									<dt class="text-[#7d8794]">Hardware</dt>
									<dd class="truncate font-mono text-[#bcc4ce]">
										{selectedNode.hardware.arch} / {selectedNode.hardware.cpu_cores}c / {selectedNode.hardware.total_ram_mb} MB
									</dd>
								</div>
								<div class="flex items-center justify-between gap-2 px-4 py-2">
									<dt class="text-[#7d8794]">OS / uptime</dt>
									<dd class="truncate font-mono text-[#bcc4ce]">
										{selectedNode.hardware.os_version} / {formatUptime(selectedNode.telemetry.uptime_secs)}
									</dd>
								</div>
							</dl>
						</div>

						<div class="flex flex-wrap items-center gap-2 border-t border-[#22262d] bg-[#101215] px-4 py-3">
							<Button href="/nodes/{selectedNode.id}" size="sm" class="flex-1">
								<ArrowSquareOutIcon size={13} />
								<span>Open full config</span>
							</Button>
							<Button
								variant="outline"
								size="sm"
								disabled={inspectorBusy}
								onclick={() => void handleInspectorRollback(selectedNode)}
							>
								<ArrowCounterClockwiseIcon size={13} />
								<span>Rollback</span>
							</Button>
							<Button
								variant="destructive"
								size="sm"
								disabled={busyIds[selectedNode.id]}
								onclick={() => void handleUnbind(selectedNode)}
							>
								Unbind
							</Button>
						</div>
					</aside>
				{/if}
			</div>
		{/if}
	</div>
</div>
