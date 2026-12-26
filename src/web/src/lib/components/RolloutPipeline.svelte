<script lang="ts">
	import type { GenerationView } from '#lib/types.js';

	interface Props {
		generation: GenerationView;
		compact?: boolean;
	}

	let { generation, compact = false }: Props = $props();

	type StageState = 'done' | 'active' | 'warn' | 'err' | 'pending';

	interface Stage {
		id: string;
		label: string;
		state: StageState;
	}

	const stages = $derived.by((): Stage[] => {
		const status = generation.status;
		const errText = (generation.error_message || '').toLowerCase();
		const isEvalError =
			errText.includes('eval') ||
			errText.includes('unknown nixpkgs') ||
			errText.includes('attribute') ||
			errText.includes('syntax error');

		if (status === 'failed' || status === 'error') {
			return [
				{ id: 'eval', label: 'Eval', state: isEvalError ? 'err' : 'done' },
				{ id: 'build', label: 'Build', state: isEvalError ? 'pending' : 'err' },
				{ id: 'sign', label: 'Sign', state: 'pending' },
				{ id: 'push', label: 'Push', state: 'pending' },
				{ id: 'probation', label: 'Probation', state: 'pending' },
				{ id: 'promoted', label: 'Promoted', state: 'pending' }
			];
		}

		if (status === 'building') {
			return [
				{ id: 'eval', label: 'Eval', state: 'done' },
				{ id: 'build', label: 'Build', state: 'active' },
				{ id: 'sign', label: 'Sign', state: 'pending' },
				{ id: 'push', label: 'Push', state: 'pending' },
				{ id: 'probation', label: 'Probation', state: 'pending' },
				{ id: 'promoted', label: 'Promoted', state: 'pending' }
			];
		}

		if (status === 'ready') {
			return [
				{ id: 'eval', label: 'Eval', state: 'done' },
				{ id: 'build', label: 'Build', state: 'done' },
				{ id: 'sign', label: 'Sign', state: generation.closure_signature ? 'done' : 'pending' },
				{ id: 'push', label: 'Push', state: 'pending' },
				{ id: 'probation', label: 'Probation', state: 'pending' },
				{ id: 'promoted', label: 'Promoted', state: 'pending' }
			];
		}

		if (status === 'rolled_back') {
			return [
				{ id: 'eval', label: 'Eval', state: 'done' },
				{ id: 'build', label: 'Build', state: 'done' },
				{ id: 'sign', label: 'Sign', state: 'done' },
				{ id: 'push', label: 'Push', state: 'done' },
				{ id: 'probation', label: compact ? 'Revert' : 'Reverted', state: 'warn' },
				{ id: 'promoted', label: 'Promoted', state: 'pending' }
			];
		}

		if (status === 'deployed') {
			return [
				{ id: 'eval', label: 'Eval', state: 'done' },
				{ id: 'build', label: 'Build', state: 'done' },
				{ id: 'sign', label: 'Sign', state: 'done' },
				{ id: 'push', label: 'Push', state: 'done' },
				{ id: 'probation', label: 'Probation', state: 'done' },
				{ id: 'promoted', label: 'Promoted', state: 'done' }
			];
		}

		return [
			{ id: 'eval', label: 'Eval', state: 'pending' },
			{ id: 'build', label: 'Build', state: 'pending' },
			{ id: 'sign', label: 'Sign', state: 'pending' },
			{ id: 'push', label: 'Push', state: 'pending' },
			{ id: 'probation', label: 'Probation', state: 'pending' },
			{ id: 'promoted', label: 'Promoted', state: 'pending' }
		];
	});

	function dotClass(state: StageState): string {
		switch (state) {
			case 'done':
				return 'bg-[#38b27a] border-[#38b27a]';
			case 'active':
				return 'bg-[#7ebae4] border-[#7ebae4]';
			case 'warn':
				return 'bg-[#d99b38] border-[#d99b38]';
			case 'err':
				return 'bg-[#df5a5a] border-[#df5a5a]';
			default:
				return 'bg-[#080a0e] border-[#3a4759]';
		}
	}

	function labelClass(state: StageState): string {
		switch (state) {
			case 'done':
				return 'text-[#c2cedb]';
			case 'active':
				return 'text-[#7ebae4]';
			case 'warn':
				return 'text-[#d99b38]';
			case 'err':
				return 'text-[#df5a5a]';
			default:
				return 'text-[#556477]';
		}
	}

	function lineClass(prevState: StageState): string {
		if (prevState === 'done') return 'bg-[#1f4b37]';
		if (prevState === 'warn') return 'bg-[#543f1c]';
		return 'bg-[#202938]';
	}
</script>

{#if compact}
	<div class="flex items-center gap-0" aria-label="Rollout pipeline">
		{#each stages as st, i (st.id)}
			{#if i > 0}
				<div class="h-px flex-1 {lineClass(stages[i - 1].state)}"></div>
			{/if}
			<div class="flex shrink-0 items-center gap-1" title="{st.label}: {st.state}">
				<span class="h-1.5 w-1.5 rounded-[1px] border {dotClass(st.state)}"></span>
				<span class="font-mono text-[9px] {labelClass(st.state)}">{st.label.slice(0, 4)}</span>
			</div>
		{/each}
	</div>
{:else}
	<div class="flex items-center overflow-x-auto px-5 py-2.5" aria-label="Rollout pipeline">
		{#each stages as st, i (st.id)}
			{#if i > 0}
				<div class="mx-2 h-px min-w-4 flex-1 {lineClass(stages[i - 1].state)}"></div>
			{/if}
			<div class="flex shrink-0 items-center gap-1.5">
				<span class="h-[7px] w-[7px] rounded-[1px] border {dotClass(st.state)}"></span>
				<span class="font-mono text-[10px] font-medium {labelClass(st.state)}">{st.label}</span>
			</div>
		{/each}
	</div>
{/if}
