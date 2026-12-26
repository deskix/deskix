<script lang="ts">
	import { tick } from 'svelte';
	import { searchPackages } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import MagnifyingGlassIcon from 'phosphor-svelte/lib/MagnifyingGlassIcon';
	import type { PackageSearchItem } from '#lib/types.js';

	interface Props {
		open: boolean;
		selectedApps: string[];
		inheritedApps?: string[];
		channel?: string;
		onAddApp: (name: string) => void;
		onRemoveApp: (name: string) => void;
		onClose: () => void;
	}

	let {
		open,
		selectedApps,
		inheritedApps = [],
		channel,
		onAddApp,
		onRemoveApp,
		onClose
	}: Props = $props();

	let query = $state('');
	let results = $state<PackageSearchItem[]>([]);
	let loading = $state(false);
	let errorMsg = $state<string | null>(null);
	let activeIndex = $state(0);
	let inputEl = $state<HTMLInputElement | null>(null);
	let debounceTimer: ReturnType<typeof setTimeout> | undefined;
	let reqSeq = 0;

	const selectedAppSet = $derived(new Set(selectedApps));
	const inheritedAppSet = $derived(new Set(inheritedApps));
	const trimmedQuery = $derived(query.trim());

	const customRows = $derived.by((): PackageSearchItem[] => {
		if (!trimmedQuery) return [];
		const exactNix = results.some((r) => r.name === trimmedQuery);
		if (exactNix) return [];
		return [
			{
				name: trimmedQuery,
				source: 'nixpkgs',
				version: '',
				description: 'Add custom nixpkgs attr'
			}
		];
	});

	const allRows = $derived([...customRows, ...results]);

	function isSelected(item: PackageSearchItem): boolean {
		return selectedAppSet.has(item.name);
	}

	function isInherited(item: PackageSearchItem): boolean {
		return inheritedAppSet.has(item.name);
	}

	function toggleItem(item: PackageSearchItem) {
		if (isInherited(item) && !isSelected(item)) return;
		if (selectedAppSet.has(item.name)) {
			onRemoveApp(item.name);
		} else {
			onAddApp(item.name);
		}
	}

	async function runSearch(q: string) {
		const seq = ++reqSeq;
		loading = true;
		errorMsg = null;
		try {
			const data = await searchPackages(q, 'nixpkgs', channel);
			if (seq !== reqSeq) return;
			results = data;
			activeIndex = 0;
		} catch (e) {
			if (seq !== reqSeq) return;
			errorMsg = e instanceof Error ? e.message : 'search failed';
		} finally {
			if (seq === reqSeq) loading = false;
		}
	}

	$effect(() => {
		if (open) {
			void tick().then(() => inputEl?.focus());
			void runSearch(query);
		}
	});

	function scheduleSearch(nextQ: string) {
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => {
			void runSearch(nextQ);
		}, 200);
	}

	function handleInput(e: Event) {
		const val = (e.currentTarget as HTMLInputElement).value;
		query = val;
		scheduleSearch(val);
	}

	function handleKeydown(e: KeyboardEvent) {
		if (!open) return;
		if (e.key === 'Escape') {
			e.preventDefault();
			onClose();
			return;
		}
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			if (allRows.length > 0) {
				activeIndex = (activeIndex + 1) % allRows.length;
			}
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			if (allRows.length > 0) {
				activeIndex = (activeIndex - 1 + allRows.length) % allRows.length;
			}
		} else if (e.key === 'Enter' && allRows[activeIndex]) {
			e.preventDefault();
			toggleItem(allRows[activeIndex]);
		}
	}
</script>

{#if open}
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="fixed inset-0 z-50 flex items-start justify-center bg-[#050608]/80 px-4 pt-20"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex max-h-[75vh] w-full max-w-xl flex-col overflow-hidden rounded-[3px] border border-[#323944] bg-[#15181c]"
			role="dialog"
			aria-modal="true"
			aria-label="Add package"
			tabindex="-1"
			onkeydown={handleKeydown}
		>
			<div class="flex items-center gap-2.5 border-b border-[#22262d] bg-[#060708] px-4 py-2.5">
				<MagnifyingGlassIcon size={15} class="shrink-0 text-[#7ebae4]" />
				<input
					bind:this={inputEl}
					type="text"
					value={query}
					oninput={handleInput}
					placeholder="Search nixpkgs..."
					class="w-full bg-transparent font-mono text-xs text-[#edf1f5] outline-none placeholder:font-sans placeholder:text-[#515a66]"
				/>
				<Button variant="ghost" size="xs" onclick={onClose}>Esc</Button>
			</div>

			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-4 py-2">
				<span class="rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]">
					nixpkgs
				</span>
				<span class="font-mono text-[11px] text-[#7d8794]">
					{#if loading}searching...{:else}{allRows.length} items{/if}
				</span>
			</div>

			{#if errorMsg}
				<div class="border-b border-[#522328] bg-[#1f1012] px-4 py-2 text-xs text-[#e05858]">
					{errorMsg}
				</div>
			{/if}

			<div class="min-h-0 flex-1 overflow-y-auto">
				{#if allRows.length === 0 && !loading}
					<div class="py-10 text-center text-xs text-[#7d8794]">
						{trimmedQuery === '' ? 'Type to search nixpkgs.' : 'No matches.'}
					</div>
				{:else}
					{#each allRows as item, i (`${item.source}:${item.name}:${i < customRows.length ? 'c' : 'r'}`)}
						{@const added = isSelected(item)}
						{@const inherited = isInherited(item)}
						{@const isCustom = i < customRows.length}
						<button
							type="button"
							class="flex w-full cursor-pointer items-center justify-between gap-3 border-b border-[#22262d] px-4 py-2 text-left {i ===
							activeIndex
								? 'bg-[#101b29]'
								: 'hover:bg-[#1b1f25]'}"
							onmouseenter={() => (activeIndex = i)}
							onclick={() => toggleItem(item)}
						>
							<div class="min-w-0 flex-1">
								<div class="flex items-center gap-2">
									<span class="truncate font-mono text-xs text-[#edf1f5]">
										{isCustom ? `+ ${item.name}` : item.name}
									</span>
									{#if item.version}
										<span class="font-mono text-[10px] text-[#515a66]">
											{item.version}
										</span>
									{/if}
								</div>
								{#if item.description}
									<div class="truncate text-[11px] text-[#7d8794]">
										{item.description}
									</div>
								{/if}
							</div>

							<div class="shrink-0 text-[11px] font-medium">
								{#if added}
									<span class="rounded-[2px] border border-[#1c4532] bg-[#0c1c15] px-1.5 py-0.5 text-[10px] text-[#34b87a]">
										Added
									</span>
								{:else if inherited}
									<span class="rounded-[2px] border border-dashed border-[#323944] bg-[#060708] px-1.5 py-0.5 text-[10px] text-[#7d8794]">
										Inherited
									</span>
								{:else}
									<span class="text-[#7ebae4]">Add</span>
								{/if}
							</div>
						</button>
					{/each}
				{/if}
			</div>

			<div class="flex items-center justify-between border-t border-[#22262d] bg-[#101215] px-4 py-2 text-[11px] text-[#515a66]">
				<span>Use arrow keys to navigate, Enter to toggle</span>
				<span>Esc to close</span>
			</div>
		</div>
	</div>
{/if}
