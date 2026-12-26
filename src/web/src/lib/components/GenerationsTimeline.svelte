<script lang="ts">
	import { onDestroy } from 'svelte';
	import { deployGeneration, rollbackNode } from '#lib/api.js';
	import RolloutPipeline from '#lib/components/RolloutPipeline.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import ArrowClockwiseIcon from 'phosphor-svelte/lib/ArrowClockwiseIcon';
	import ArrowCounterClockwiseIcon from 'phosphor-svelte/lib/ArrowCounterClockwiseIcon';
	import ShieldCheckIcon from 'phosphor-svelte/lib/ShieldCheckIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import { formatLabel, formatRelative, formatTime, shortGen, statusColorClass } from '#lib/policy.js';
	import type { GenerationView, NodeView } from '#lib/types.js';

	interface Props {
		targetType: 'group' | 'node';
		targetId: string;
		currentStorePath?: string;
		desiredStorePath?: string;
		groupNodes?: NodeView[];
		generations: GenerationView[];
		variant?: 'full' | 'rail';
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
		variant = 'full',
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

	const isRail = $derived(variant === 'rail');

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

	function nodeDotClass(gen: GenerationView, isActive: boolean, isDesired: boolean): string {
		if (isActive) return 'bg-[#38b27a] ring-4 ring-[#0c1f17]';
		if (isDesired || gen.status === 'building' || gen.status === 'rolled_back') {
			return 'bg-[#d99b38] ring-4 ring-[#1e170b]';
		}
		if (gen.status === 'failed' || gen.status === 'error') {
			return 'bg-[#df5a5a] ring-4 ring-[#221114]';
		}
		if (gen.status === 'ready') return 'bg-[#7ebae4] ring-4 ring-[#132338]';
		return 'bg-[#5277c3] ring-4 ring-[#0f131a]';
	}

	function cardBorderClass(gen: GenerationView, isActive: boolean, isDesired: boolean): string {
		if (isActive) return 'border-[#1f4b37] bg-[#0e1b17]';
		if (isDesired) return 'border-[#543f1c] bg-[#19150e]';
		if (gen.status === 'failed' || gen.status === 'error') {
			return 'border-[#59262c] bg-[#191013]';
		}
		if (gen.status === 'ready') return 'border-[#2a4a73] bg-[#111927]';
		return 'border-[#202938] bg-[#141923]';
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

<div class="flex flex-col">
	<div
		class="flex items-center justify-between gap-2 border-b border-[#202938] bg-[#0f131a] {isRail
			? 'px-4 py-2.5'
			: 'px-5 py-2.5'}"
	>
		<div class="flex items-center gap-2">
			<span class="text-xs font-semibold text-[#eaf0f6]">Generations</span>
			<span class="rounded-[3px] border border-[#202938] bg-[#141923] px-1.5 py-0 font-mono text-[10px] text-[#8392a5]">
				{generations.length}
			</span>
		</div>
		<div class="flex items-center gap-1.5">
			{#if targetType === 'node'}
				<Button
					variant="outline"
					size="xs"
					disabled={busyId === '__prev__'}
					onclick={handleRollbackPrevious}
					title="Rollback to previous generation"
				>
					<ArrowCounterClockwiseIcon size={12} />
					<span>{isRail ? 'Prev' : 'Rollback previous'}</span>
				</Button>
			{/if}
			<Button variant="ghost" size="icon-xs" onclick={onRefresh} aria-label="Refresh generations" title="Refresh">
				<ArrowClockwiseIcon size={13} />
			</Button>
		</div>
	</div>

	{#if errorMsg}
		<div class="border-b border-[#59262c] bg-[#221114] px-4 py-2 text-xs text-[#df5a5a]">
			{errorMsg}
		</div>
	{/if}
	{#if noticeMsg}
		<div class="flex items-center justify-between gap-3 border-b border-[#1f4b37] bg-[#0c1f17] px-4 py-2 text-xs text-[#38b27a]">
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

	<div class={isRail ? 'p-4' : 'max-w-[920px] p-5'}>
		{#if generations.length === 0}
			<div class="rounded-[4px] border border-dashed border-[#2c394d] bg-[#141923] py-12 text-center text-xs text-[#556477]">
				No generations built yet.
			</div>
		{:else}
			<div class="relative space-y-3 pl-5">
				<div
					class="pointer-events-none absolute top-3 bottom-3 left-[4px] w-px bg-[#243144]"
					aria-hidden="true"
				></div>

				{#each generations as gen, idx (gen.id)}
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
					{@const showPipeline =
						idx === 0 || isActive || isDesired || gen.status === 'building' || gen.status === 'rolled_back'}
					<article class="relative">
						<span
							class="absolute top-3.5 -left-[19px] h-[7px] w-[7px] rounded-full {nodeDotClass(gen, isActive, isDesired)}"
							aria-hidden="true"
						></span>

						<div class="rounded-[4px] border {cardBorderClass(gen, isActive, isDesired)} {isRail ? 'p-3' : 'p-4'}">
							<div class="flex flex-wrap items-start justify-between gap-2">
								<div class="min-w-0 space-y-1">
									<div class="flex flex-wrap items-center gap-1.5">
										{#if isActive}
											<span class="rounded-[3px] border border-[#1f4b37] bg-[#0c1f17] px-1.5 py-0.5 text-[10px] font-medium text-[#38b27a]">
												Active
											</span>
										{:else if isDesired}
											<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
												Target
											</span>
										{/if}
										<span class="rounded-[3px] border px-1.5 py-0.5 text-[10px] font-medium capitalize {statusColorClass(gen.status)}">
											{formatLabel(gen.status)}
										</span>
										{#if gen.closure_signature}
											<span class="inline-flex items-center gap-1 rounded-[3px] border border-[#2a4a73] bg-[#132338] px-1.5 py-0.5 text-[10px] font-medium text-[#7ebae4]">
												<ShieldCheckIcon size={10} />
												<span>Signed</span>
											</span>
										{/if}
										{#if !isRail}
											<span class="text-[11px] text-[#556477]">{gen.target_type}</span>
										{/if}
									</div>
									<div class="truncate font-mono text-xs font-medium text-[#eaf0f6]" title={gen.label || gen.id}>
										{gen.label || gen.id.slice(0, 8)}
									</div>
								</div>

								<span class="shrink-0 font-mono text-[10px] text-[#8392a5]" title={formatTime(gen.created_at)}>
									{formatRelative(gen.created_at)}
								</span>
							</div>

							{#if showPipeline}
								<div class="mt-2.5 rounded-[3px] border border-[#202938] bg-[#080a0e] px-2.5 py-1.5">
									<RolloutPipeline generation={gen} compact={true} />
								</div>
							{/if}

							{#if gen.store_path}
								<div class="mt-2">
									<code
										class="inline-block max-w-full truncate rounded-[3px] border border-[#202938] bg-[#080a0e] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]"
										title={gen.store_path}
									>
										{shortGen(gen.store_path)}
									</code>
								</div>
							{/if}

							{#if gen.error_message}
								<div class="mt-2 line-clamp-2 rounded-[3px] border border-[#59262c] bg-[#221114] px-2 py-1 font-mono text-[11px] text-[#df5a5a]" title={gen.error_message}>
									{gen.error_message}
								</div>
							{/if}

							<div class="mt-2.5 flex flex-wrap items-center gap-1.5 border-t border-[#202938]/80 pt-2">
								<Button variant="ghost" size="xs" onclick={() => onOpenLogs(gen.id)}>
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
										class="ml-auto"
										disabled={busyId === gen.id}
										onclick={() => handleRollbackTo(gen)}
									>
										Rollback
									</Button>
								{:else if targetType === 'group' && deployable}
									<div class="ml-auto flex items-center gap-1">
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
										<Button
											variant="outline"
											size="xs"
											disabled={busyId === gen.id}
											onclick={() => handleDeploy(gen)}
										>
											Deploy
										</Button>
									</div>
								{/if}
							</div>

							{#if canaryGenId === gen.id}
								<div class="mt-2.5 space-y-2 rounded-[3px] border border-[#202938] bg-[#080a0e] p-2.5">
									<div class="flex items-center justify-between gap-2 text-[11px] text-[#8392a5]">
										<span>Select canary nodes</span>
										<Button
											size="xs"
											disabled={canarySelection.length === 0 || busyId === gen.id}
											onclick={() => handleDeploy(gen, canarySelection)}
										>
											Deploy ({canarySelection.length})
										</Button>
									</div>
									<div class="flex flex-wrap gap-1.5">
										{#each groupNodes as n (n.id)}
											<label class="flex cursor-pointer items-center gap-1.5 rounded-[3px] border border-[#2c394d] bg-[#141923] px-2 py-1 font-mono text-[11px]">
												<input
													type="checkbox"
													checked={canarySelection.includes(n.id)}
													onchange={() => toggleCanaryNode(n.id)}
													class="h-3.5 w-3.5 accent-[#5277c3]"
												/>
												<span class="text-[#eaf0f6]">{n.hostname}</span>
												<span class="text-[10px] {n.status === 'online' ? 'text-[#38b27a]' : 'text-[#8392a5]'}">
													{n.status}
												</span>
											</label>
										{/each}
									</div>
								</div>
							{/if}

							{#if expandedId === gen.id}
								<div class="mt-2.5 space-y-2.5 border-t border-[#202938] pt-2.5">
									<div>
										<div class="mb-1 text-[11px] font-medium text-[#8392a5]">Settings snapshot</div>
										<pre class="max-h-48 overflow-auto rounded-[3px] border border-[#202938] bg-[#080a0e] p-2.5 font-mono text-[11px] text-[#c2cedb]">{gen.policy_snapshot}</pre>
									</div>
									{#if gen.custom_nix_snapshot}
										<div>
											<div class="mb-1 text-[11px] font-medium text-[#8392a5]">Nix snapshot</div>
											<pre class="max-h-48 overflow-auto rounded-[3px] border border-[#202938] bg-[#080a0e] p-2.5 font-mono text-[11px] text-[#c2cedb]">{gen.custom_nix_snapshot}</pre>
										</div>
									{/if}
								</div>
							{/if}
						</div>
					</article>
				{/each}
			</div>
		{/if}
	</div>
</div>
