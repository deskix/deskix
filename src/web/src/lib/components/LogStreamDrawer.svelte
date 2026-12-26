<script lang="ts">
	import { tick } from 'svelte';
	import { buildWsUrl, getGeneration } from '#lib/api.js';
	import RolloutPipeline from '#lib/components/RolloutPipeline.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import CheckIcon from 'phosphor-svelte/lib/CheckIcon';
	import CopyIcon from 'phosphor-svelte/lib/CopyIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
	import { formatLabel, shortGen, statusColorClass } from '#lib/policy.js';
	import type { GenerationView, LogChunk } from '#lib/types.js';

	interface Props {
		generationId: string | null;
		onClose: () => void;
		onGenerationDone?: () => void;
	}

	let { generationId, onClose, onGenerationDone }: Props = $props();

	interface LogLine {
		stream: string;
		line: string;
	}

	let gen = $state<GenerationView | null>(null);
	let lines = $state<LogLine[]>([]);
	let follow = $state(true);
	let copied = $state(false);
	let errorMsg = $state<string | null>(null);
	let scrollEl = $state<HTMLDivElement | null>(null);

	function lineColor(stream: string): string {
		if (stream === 'stderr') return 'text-[#e05858]';
		if (stream === 'status' || stream === 'node') return 'text-[#7ebae4]';
		return 'text-[#bcc4ce]';
	}

	function inferStream(line: string): string {
		if (
			line.startsWith('rolling back') ||
			line.startsWith('Failed ') ||
			line.startsWith('error:') ||
			line.includes('activation failed') ||
			line.includes('boot promotion failed')
		) {
			return 'stderr';
		}
		return 'stdout';
	}

	function scrollToBottom() {
		if (!follow || !scrollEl) return;
		void tick().then(() => {
			if (scrollEl) scrollEl.scrollTop = scrollEl.scrollHeight;
		});
	}

	async function copyLogs() {
		try {
			await navigator.clipboard.writeText(lines.map((l) => l.line).join('\n'));
			copied = true;
			setTimeout(() => {
				copied = false;
			}, 1500);
		} catch {
			// clipboard unavailable
		}
	}

	$effect(() => {
		const id = generationId;
		if (!id) {
			gen = null;
			lines = [];
			errorMsg = null;
			return;
		}

		let closed = false;
		let ws: WebSocket | null = null;
		let pollTimer: ReturnType<typeof setInterval> | undefined;

		const init = async () => {
			try {
				const data = await getGeneration(id);
				if (closed) return;
				gen = data;
				if (data.build_log) {
					lines = data.build_log
						.split('\n')
						.filter((l) => l.length > 0)
						.map((l) => ({ stream: inferStream(l), line: l }));
				} else {
					lines = [];
				}
				errorMsg = null;
				scrollToBottom();
			} catch (e) {
				if (closed) return;
				errorMsg = e instanceof Error ? e.message : 'failed to load generation';
			}

			if (closed) return;

			ws = new WebSocket(buildWsUrl(`/ws/logs?job_id=${encodeURIComponent(id)}`));
			ws.onmessage = (event) => {
				try {
					const chunk = JSON.parse(event.data as string) as LogChunk;
					lines = [...lines, { stream: chunk.stream, line: chunk.line }];
					scrollToBottom();
				} catch {
					// ignore malformed frame
				}
			};

			pollTimer = setInterval(async () => {
				if (closed) return;
				try {
					const latest = await getGeneration(id);
					if (closed) return;
					const prevStatus = gen?.status;
					gen = latest;
					if (prevStatus && prevStatus !== latest.status) {
						onGenerationDone?.();
					}
				} catch {
					// keep retrying silently
				}
			}, 2000);
		};

		void init();

		return () => {
			closed = true;
			if (pollTimer) clearInterval(pollTimer);
			if (ws) ws.close();
		};
	});
</script>

{#if generationId}
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="fixed inset-0 z-50 flex justify-end bg-[#050608]/80"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex h-full w-full max-w-2xl flex-col border-l border-[#323944] bg-[#15181c]"
			role="dialog"
			aria-modal="true"
			aria-label="Build logs"
			tabindex="-1"
		>
			<div class="flex flex-wrap items-center justify-between gap-2 border-b border-[#22262d] bg-[#101215] px-5 py-3">
				<div class="space-y-0.5">
					<div class="flex items-center gap-2">
						<h2 class="font-sans text-sm font-semibold text-[#edf1f5]">Logs</h2>
						{#if gen}
							<span class="rounded-[2px] border px-1.5 py-0.5 text-[10px] font-medium capitalize {statusColorClass(gen.status)}">
								{formatLabel(gen.status)}
							</span>
						{/if}
					</div>
					<div class="font-mono text-[11px] text-[#7d8794]">
						{generationId}
						{#if gen?.store_path}
							/ <span class="text-[#7ebae4]">{shortGen(gen.store_path)}</span>
						{/if}
					</div>
				</div>

				<div class="flex items-center gap-1.5">
					<Button variant={follow ? 'secondary' : 'ghost'} size="xs" onclick={() => (follow = !follow)}>
						Follow: {follow ? 'On' : 'Off'}
					</Button>
					<Button variant="outline" size="xs" onclick={copyLogs}>
						{#if copied}
							<CheckIcon size={12} class="text-[#34b87a]" />
							<span>Copied</span>
						{:else}
							<CopyIcon size={12} />
							<span>Copy</span>
						{/if}
					</Button>
					<Button variant="ghost" size="icon-xs" onclick={onClose} aria-label="Close">
						<XIcon size={14} />
					</Button>
				</div>
			</div>

			{#if gen}
				<div class="border-b border-[#22262d] bg-[#090a0c]">
					<RolloutPipeline generation={gen} />
				</div>
			{/if}

			{#if errorMsg}
				<div class="border-b border-[#522328] bg-[#1f1012] px-4 py-2 text-xs text-[#e05858]">
					{errorMsg}
				</div>
			{/if}

			{#if gen?.error_message}
				<div class="border-b border-[#522328] bg-[#1f1012] px-4 py-2 font-mono text-xs text-[#e05858]">
					{gen.error_message}
				</div>
			{/if}

			<div
				bind:this={scrollEl}
				class="min-h-0 flex-1 overflow-auto bg-[#060708] p-4 font-mono text-[11px] leading-relaxed"
			>
				{#if lines.length === 0}
					<div class="py-10 text-center font-sans text-xs text-[#7d8794]">
						{gen?.status === 'building' ? 'Waiting for output...' : 'No log output.'}
					</div>
				{:else}
					{#each lines as item, idx (idx)}
						<div class="whitespace-pre-wrap break-all {lineColor(item.stream)}">
							{item.line}
						</div>
					{/each}
				{/if}
			</div>
		</div>
	</div>
{/if}
