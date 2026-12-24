<script lang="ts">
	import { onMount } from 'svelte';
	import {
		approveBinding,
		deleteNode,
		listBindings,
		listGroups,
		listNodes,
		rejectBinding
	} from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { formatBindCode, formatUptime, pct, shortGen } from '#lib/policy.js';
	import type { GroupView, NodeView, PendingBindingView } from '#lib/types.js';

	let nodes = $state<NodeView[]>([]);
	let bindings = $state<PendingBindingView[]>([]);
	let groups = $state<GroupView[]>([]);
	let selectedGroupByBind = $state<Record<string, string>>({});
	let busyIds = $state<Record<string, boolean>>({});
	let errorMsg = $state<string | null>(null);

	const onlineCount = $derived(nodes.filter((n) => n.status === 'online').length);

	async function refreshAll() {
		try {
			const [nList, bList, gList] = await Promise.all([
				listNodes(),
				listBindings(),
				listGroups()
			]);
			nodes = nList;
			bindings = bList;
			groups = gList;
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

	onMount(() => {
		void refreshAll();
		const timer = setInterval(() => void refreshAll(), 2000);
		return () => clearInterval(timer);
	});
</script>

<div class="space-y-6">
	{#if errorMsg}
		<div class="border border-destructive/50 px-4 py-3 text-xs text-destructive">
			{errorMsg}
		</div>
	{/if}

	<div class="grid gap-4 sm:grid-cols-3">
		<Card.Root class="shadow-none">
			<Card.Header class="pb-2">
				<Card.Description>Nodes</Card.Description>
				<Card.Title class="font-mono text-3xl font-bold">{nodes.length}</Card.Title>
			</Card.Header>
		</Card.Root>
		<Card.Root class="shadow-none">
			<Card.Header class="pb-2">
				<Card.Description>Online</Card.Description>
				<Card.Title class="font-mono text-3xl font-bold text-emerald-500">{onlineCount}</Card.Title>
			</Card.Header>
		</Card.Root>
		<Card.Root class="shadow-none">
			<Card.Header class="pb-2">
				<Card.Description>Pending</Card.Description>
				<Card.Title class="font-mono text-3xl font-bold {bindings.length > 0 ? 'text-amber-500' : ''}">
					{bindings.length}
				</Card.Title>
			</Card.Header>
		</Card.Root>
	</div>

	{#if bindings.length > 0}
		<Card.Root class="border-amber-500/40 shadow-none">
			<Card.Header class="pb-3">
				<Card.Title class="text-base">Bind Requests</Card.Title>
			</Card.Header>
			<Card.Content class="space-y-3">
				{#each bindings as b (b.id)}
					<div class="flex flex-col justify-between gap-4 border bg-black p-4 sm:flex-row sm:items-center">
						<div class="space-y-1">
							<div class="flex items-center gap-3">
								<span class="font-semibold">{b.hostname}</span>
								<span class="border border-amber-500/40 px-2.5 py-0.5 font-mono text-sm font-bold tracking-wider text-amber-400">
									{formatBindCode(b.bind_code)}
								</span>
							</div>
							<p class="font-mono text-xs text-muted-foreground">
								{b.hardware.os_version} / {b.hardware.arch} / {b.hardware.cpu_cores}c / {Math.round(b.hardware.total_ram_mb / 1024)}G
							</p>
						</div>

						<div class="flex flex-wrap items-center gap-2">
							<select
								bind:value={selectedGroupByBind[b.id]}
								class="h-8 border bg-black px-2.5 text-xs"
							>
								{#each groups as g (g.id)}
									<option value={g.id}>{g.name}</option>
								{/each}
							</select>
							<Button
								size="sm"
								disabled={busyIds[b.id]}
								onclick={() => handleApprove(b.id)}
							>
								Approve
							</Button>
							<Button
								size="sm"
								variant="ghost"
								disabled={busyIds[b.id]}
								onclick={() => handleReject(b.id)}
							>
								Reject
							</Button>
						</div>
					</div>
				{/each}
			</Card.Content>
		</Card.Root>
	{/if}

	<Card.Root class="shadow-none">
		<Card.Header class="pb-3">
			<Card.Title class="text-base">Fleet</Card.Title>
		</Card.Header>
		<Card.Content>
			{#if nodes.length === 0}
				<div class="py-10 text-center text-xs text-muted-foreground">
					No nodes bound.
				</div>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Node</Table.Head>
							<Table.Head>System</Table.Head>
							<Table.Head>CPU</Table.Head>
							<Table.Head>Memory</Table.Head>
							<Table.Head>Disk (/)</Table.Head>
							<Table.Head>Generation</Table.Head>
							<Table.Head class="text-right"></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each nodes as node (node.id)}
							{@const cpuPct = Math.min(100, Math.round(node.telemetry.cpu_percent))}
							{@const ramPct = pct(node.telemetry.ram_used_mb, node.telemetry.ram_total_mb)}
							{@const diskPct = pct(node.telemetry.disk_used_gb, node.telemetry.disk_total_gb)}
							{@const isSyncing =
								Boolean(node.desired_store_path) &&
								node.desired_store_path !== node.current_store_path}
							<Table.Row>
								<Table.Cell>
									<div class="flex items-center gap-2.5">
										<span
											class="h-2 w-2 rounded-full {node.status === 'online'
												? 'bg-emerald-500'
												: 'bg-neutral-600'}"
										></span>
										<div>
											<div class="flex items-center gap-2">
												<a
													href="/nodes/{node.id}"
													class="font-medium hover:underline"
												>
													{node.hostname}
												</a>
												<span
													class="text-[10px] {node.status === 'online'
														? 'text-emerald-500'
														: 'text-neutral-500'}"
												>
													{node.status}
												</span>
											</div>
											<div class="font-mono text-xs text-muted-foreground">
												<a href="/groups/{node.group_id}" class="hover:text-foreground hover:underline">
													{node.group_id}
												</a>
												/ {formatUptime(node.telemetry.uptime_secs)}
											</div>
										</div>
									</div>
								</Table.Cell>

								<Table.Cell class="text-xs text-muted-foreground">
									<div class="text-foreground">{node.hardware.os_version}</div>
									<div class="font-mono">{node.hardware.cpu_cores}c / {node.hardware.arch}</div>
								</Table.Cell>

								<Table.Cell class="w-28">
									<div class="font-mono text-xs">{node.telemetry.cpu_percent.toFixed(1)}%</div>
									<div class="mt-1.5 h-1 w-full overflow-hidden bg-neutral-800">
										<div
											class="h-full transition-all {cpuPct >= 85 ? 'bg-amber-500' : 'bg-neutral-300'}"
											style="width: {cpuPct}%"
										></div>
									</div>
								</Table.Cell>

								<Table.Cell class="w-36">
									<div class="font-mono text-xs">
										{node.telemetry.ram_used_mb} / {node.telemetry.ram_total_mb} MB
									</div>
									<div class="mt-1.5 h-1 w-full overflow-hidden bg-neutral-800">
										<div
											class="h-full transition-all {ramPct >= 85 ? 'bg-amber-500' : 'bg-neutral-300'}"
											style="width: {ramPct}%"
										></div>
									</div>
								</Table.Cell>

								<Table.Cell class="w-36">
									<div class="font-mono text-xs">
										{node.telemetry.disk_used_gb.toFixed(1)} / {node.telemetry.disk_total_gb.toFixed(1)} GB
									</div>
									<div class="mt-1.5 h-1 w-full overflow-hidden bg-neutral-800">
										<div
											class="h-full transition-all {diskPct >= 85 ? 'bg-red-500' : 'bg-neutral-300'}"
											style="width: {diskPct}%"
										></div>
									</div>
								</Table.Cell>

								<Table.Cell>
									<div class="flex items-center gap-1.5">
										<code
											title={node.telemetry.active_generation}
											class="border bg-black px-2 py-0.5 font-mono text-xs text-neutral-300"
										>
											{shortGen(node.telemetry.active_generation)}
										</code>
										{#if isSyncing}
											<span class="border border-amber-500/40 px-1.5 py-0.5 text-[10px] text-amber-400">
												Syncing
											</span>
										{/if}
									</div>
								</Table.Cell>

								<Table.Cell class="text-right">
									<div class="flex items-center justify-end gap-1">
										<Button href="/nodes/{node.id}" size="xs" variant="outline">
											Configure
										</Button>
										<Button
											size="xs"
											variant="ghost"
											class="text-muted-foreground hover:text-destructive"
											disabled={busyIds[node.id]}
											onclick={() => handleUnbind(node)}
										>
											Unbind
										</Button>
									</div>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>
</div>
