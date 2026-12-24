<script lang="ts">
	import { onDestroy } from 'svelte';
	import { deployGeneration, rollbackNode } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { formatLabel, formatRelative, formatTime, shortGen, statusColorClass } from '#lib/policy.js';
	import type { GenerationView, NodeView } from '#lib/types.js';

	interface Props {
		targetType: 'group' | 'node';
		targetId: string;
		currentStorePath?: string;
		desiredStorePath?: string;
		groupNodes?: NodeView[];
		generations: GenerationView[];
		onRefresh: () => Promise<void>;
		onOpenLogs: (generationId: string) => void;
	}

	let {
		targetType,
		targetId,
		currentStorePath = '',
		desiredStorePath = '',
		groupNodes = [],
		generations,
		onRefresh,
		onOpenLogs
	}: Props = $props();

	let busyId = $state<string | null>(null);
	let errorMsg = $state<string | null>(null);
	let noticeMsg = $state<string | null>(null);
	let noticeTimer: ReturnType<typeof setTimeout> | null = null;
	let expandedId = $state<string | null>(null);
	let canaryGenId = $state<string | null>(null);
	let canarySelection = $state<string[]>([]);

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

	onDestroy(() => {
		if (noticeTimer) clearTimeout(noticeTimer);
	});

	function isDeployable(gen: GenerationView): boolean {
		return (
			['ready', 'deployed', 'rolled_back'].includes(gen.status) &&
			Boolean(gen.store_path) &&
			Boolean(gen.closure_signature)
		);
	}

	async function handleRollbackPrevious() {
		busyId = '__prev__';
		errorMsg = null;
		clearNotice();
		try {
			const res = await rollbackNode(targetId);
			showNotice(`Rollback queued (${res.notified_nodes} notified)`);
			await onRefresh();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'rollback failed';
		} finally {
			busyId = null;
		}
	}

	async function handleRollbackTo(gen: GenerationView) {
		busyId = gen.id;
		errorMsg = null;
		clearNotice();
		try {
			const res = await rollbackNode(targetId, gen.id);
			showNotice(`Rollback queued -> ${shortGen(res.store_path)}`);
			await onRefresh();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'rollback failed';
		} finally {
			busyId = null;
		}
	}

	async function handleDeploy(gen: GenerationView, nodeIds?: string[]) {
		busyId = gen.id;
		errorMsg = null;
		clearNotice();
		try {
			const res = await deployGeneration(gen.id, nodeIds);
			showNotice(
				nodeIds && nodeIds.length > 0
					? `Canary deploy queued (${nodeIds.length} target, ${res.notified_nodes} online)`
					: `Deploy queued (${res.notified_nodes} online)`
			);
			canaryGenId = null;
			canarySelection = [];
			await onRefresh();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'deploy failed';
		} finally {
			busyId = null;
		}
	}

	function openCanary(genId: string) {
		if (canaryGenId === genId) {
			canaryGenId = null;
			return;
		}
		canaryGenId = genId;
		const preferred = groupNodes.find((n) => n.status === 'online') ?? groupNodes[0];
		canarySelection = preferred ? [preferred.id] : [];
	}

	function toggleCanaryNode(id: string) {
		if (canarySelection.includes(id)) {
			canarySelection = canarySelection.filter((x) => x !== id);
		} else {
			canarySelection = [...canarySelection, id];
		}
	}
</script>

<div class="space-y-3">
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

	<Card.Root class="shadow-none">
		<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
			<Card.Title class="text-sm">Generations</Card.Title>
			<div class="flex items-center gap-2">
				{#if targetType === 'node'}
					<Button
						variant="outline"
						size="xs"
						disabled={busyId === '__prev__'}
						onclick={handleRollbackPrevious}
					>
						Rollback Previous
					</Button>
				{/if}
				<Button variant="ghost" size="xs" onclick={onRefresh}>Refresh</Button>
			</div>
		</Card.Header>
		<Card.Content class="p-0">
			{#if generations.length === 0}
				<div class="py-10 text-center text-xs text-muted-foreground">
					No generations built yet.
				</div>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Status</Table.Head>
							<Table.Head>Label / Scope</Table.Head>
							<Table.Head>Store Path</Table.Head>
							<Table.Head>Created</Table.Head>
							<Table.Head class="text-right">Actions</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each generations as gen (gen.id)}
							{@const isActive =
								targetType === 'node' &&
								Boolean(gen.store_path) &&
								gen.store_path === currentStorePath}
							{@const isDesired =
								targetType === 'node' &&
								Boolean(gen.store_path) &&
								gen.store_path === desiredStorePath &&
								!isActive}
							{@const deployable = isDeployable(gen)}
							<Table.Row>
								<Table.Cell>
									<div class="flex flex-wrap items-center gap-1.5">
										<span
											class="border px-1.5 py-0.5 text-[10px] uppercase {statusColorClass(
												gen.status
											)}"
										>
											{formatLabel(gen.status)}
										</span>
										{#if isActive}
											<span class="border border-emerald-500/40 px-1.5 py-0.5 text-[10px] text-emerald-500">
												ACTIVE
											</span>
										{:else if isDesired}
											<span class="border border-amber-500/40 px-1.5 py-0.5 text-[10px] text-amber-400">
												TARGET
											</span>
										{/if}
									</div>
								</Table.Cell>

								<Table.Cell class="text-xs">
									<div class="font-medium">{gen.label || gen.id.slice(0, 8)}</div>
									<div class="text-[11px] text-muted-foreground">
										{gen.target_type}
									</div>
									{#if gen.error_message}
										<div class="mt-0.5 max-w-xs truncate font-mono text-[11px] text-red-500" title={gen.error_message}>
											{gen.error_message}
										</div>
									{/if}
								</Table.Cell>

								<Table.Cell>
									{#if gen.store_path}
										<code class="border bg-black px-1.5 py-0.5 font-mono text-[11px]" title={gen.store_path}>
											{shortGen(gen.store_path)}
										</code>
									{:else}
										<span class="font-mono text-xs text-muted-foreground">-</span>
									{/if}
								</Table.Cell>

								<Table.Cell class="text-[11px] text-muted-foreground" title={formatTime(gen.created_at)}>
									{formatRelative(gen.created_at)}
								</Table.Cell>

								<Table.Cell class="text-right">
									<div class="flex flex-wrap items-center justify-end gap-1">
										<Button
											variant="ghost"
											size="xs"
											onclick={() => onOpenLogs(gen.id)}
										>
											Logs
										</Button>
										<Button
											variant="ghost"
											size="xs"
											onclick={() => (expandedId = expandedId === gen.id ? null : gen.id)}
										>
											Snapshot
										</Button>
										{#if targetType === 'node' && deployable && !isActive}
											<Button
												variant="outline"
												size="xs"
												disabled={busyId === gen.id}
												onclick={() => handleRollbackTo(gen)}
											>
												Rollback
											</Button>
										{:else if targetType === 'group' && deployable}
											<Button
												variant="outline"
												size="xs"
												disabled={busyId === gen.id}
												onclick={() => handleDeploy(gen)}
											>
												Deploy
											</Button>
											{#if groupNodes.length > 0}
												<Button
													variant="ghost"
													size="xs"
													disabled={busyId === gen.id}
													onclick={() => openCanary(gen.id)}
												>
													Canary
												</Button>
											{/if}
										{/if}
									</div>
								</Table.Cell>
							</Table.Row>

							{#if canaryGenId === gen.id}
								<Table.Row class="bg-black">
									<Table.Cell colspan={5} class="p-3">
										<div class="space-y-2">
											<div class="flex items-center justify-between text-[11px] text-muted-foreground">
												<span>Select canary nodes</span>
												<Button
													size="xs"
													disabled={canarySelection.length === 0 || busyId === gen.id}
													onclick={() => handleDeploy(gen, canarySelection)}
												>
													Deploy Canary ({canarySelection.length})
												</Button>
											</div>
											<div class="flex flex-wrap gap-2">
												{#each groupNodes as n (n.id)}
													<label class="flex cursor-pointer items-center gap-1.5 border bg-[#050505] px-2 py-1 text-xs">
														<input
															type="checkbox"
															checked={canarySelection.includes(n.id)}
															onchange={() => toggleCanaryNode(n.id)}
															class="h-3.5 w-3.5 accent-white"
														/>
														<span>{n.hostname}</span>
														<span
															class="text-[10px] {n.status === 'online'
																? 'text-emerald-500'
																: 'text-muted-foreground'}"
														>
															{n.status}
														</span>
													</label>
												{/each}
											</div>
										</div>
									</Table.Cell>
								</Table.Row>
							{/if}

							{#if expandedId === gen.id}
								<Table.Row class="bg-black">
									<Table.Cell colspan={5} class="space-y-3 p-3">
										<div>
											<div class="mb-1 text-[10px] uppercase tracking-wider text-muted-foreground">
												Settings Snapshot
											</div>
											<pre class="max-h-52 overflow-auto border bg-[#050505] p-2.5 font-mono text-[11px] text-neutral-300">{gen.policy_snapshot}</pre>
										</div>
										{#if gen.custom_nix_snapshot}
											<div>
												<div class="mb-1 text-[10px] uppercase tracking-wider text-muted-foreground">
													Nix Snapshot
												</div>
												<pre class="max-h-52 overflow-auto border bg-[#050505] p-2.5 font-mono text-[11px] text-neutral-300">{gen.custom_nix_snapshot}</pre>
											</div>
										{/if}
									</Table.Cell>
								</Table.Row>
							{/if}
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>
</div>
