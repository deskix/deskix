<script lang="ts">
	import { tick } from 'svelte';
	import { searchPackages } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { PackageSearchItem } from '#lib/types.js';

	interface Props {
		open: boolean;
		selectedApps: string[];
		selectedFlatpaks: string[];
		inheritedApps?: string[];
		inheritedFlatpaks?: string[];
		channel?: string;
		onAddApp: (name: string) => void;
		onRemoveApp: (name: string) => void;
		onAddFlatpak: (id: string) => void;
		onRemoveFlatpak: (id: string) => void;
		onClose: () => void;
	}

	let {
		open,
		selectedApps,
		selectedFlatpaks,
		inheritedApps = [],
		inheritedFlatpaks = [],
		channel,
		onAddApp,
		onRemoveApp,
		onAddFlatpak,
		onRemoveFlatpak,
		onClose
	}: Props = $props();

	let query = $state('');
	let kind = $state<'all' | 'nixpkgs' | 'flatpak'>('all');
	let results = $state<PackageSearchItem[]>([]);
	let loading = $state(false);
	let errorMsg = $state<string | null>(null);
	let activeIndex = $state(0);
	let inputEl = $state<HTMLInputElement | null>(null);
	let debounceTimer: ReturnType<typeof setTimeout> | undefined;
	let reqSeq = 0;

	const selectedAppSet = $derived(new Set(selectedApps));
	const selectedFlatpakSet = $derived(new Set(selectedFlatpaks));
	const inheritedAppSet = $derived(new Set(inheritedApps));
	const inheritedFlatpakSet = $derived(new Set(inheritedFlatpaks));

	const trimmedQuery = $derived(query.trim());

	const customRows = $derived.by((): PackageSearchItem[] => {
		if (!trimmedQuery) return [];
		const out: PackageSearchItem[] = [];
		const exactNix = results.some(
			(r) => r.source === 'nixpkgs' && r.name === trimmedQuery
		);
		const exactFp = results.some(
			(r) => r.source === 'flatpak' && r.name === trimmedQuery
		);
		if ((kind === 'all' || kind === 'nixpkgs') && !exactNix) {
			out.push({
				name: trimmedQuery,
				source: 'nixpkgs',
				version: '',
				description: 'Add custom nixpkgs attr'
			});
		}
		if ((kind === 'all' || kind === 'flatpak') && !exactFp && trimmedQuery.includes('.')) {
			out.push({
				name: trimmedQuery,
				source: 'flatpak',
				version: '',
				description: 'Add custom flatpak ID'
			});
		}
		return out;
	});

	const allRows = $derived([...customRows, ...results]);

	function isSelected(item: PackageSearchItem): boolean {
		return item.source === 'nixpkgs'
			? selectedAppSet.has(item.name)
			: selectedFlatpakSet.has(item.name);
	}

	function isInherited(item: PackageSearchItem): boolean {
		return item.source === 'nixpkgs'
			? inheritedAppSet.has(item.name)
			: inheritedFlatpakSet.has(item.name);
	}

	function toggleItem(item: PackageSearchItem) {
		if (isInherited(item) && !isSelected(item)) return;
		if (item.source === 'nixpkgs') {
			if (selectedAppSet.has(item.name)) {
				onRemoveApp(item.name);
			} else {
				onAddApp(item.name);
			}
		} else {
			if (selectedFlatpakSet.has(item.name)) {
				onRemoveFlatpak(item.name);
			} else {
				onAddFlatpak(item.name);
			}
		}
	}

	async function runSearch(q: string, k: 'all' | 'nixpkgs' | 'flatpak') {
		const seq = ++reqSeq;
		loading = true;
		errorMsg = null;
		try {
			const data = await searchPackages(q, k, channel);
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
			void runSearch(query, kind);
		}
	});

	function scheduleSearch(nextQ: string, nextKind: 'all' | 'nixpkgs' | 'flatpak') {
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => {
			void runSearch(nextQ, nextKind);
		}, 200);
	}

	function handleInput(e: Event) {
		const val = (e.currentTarget as HTMLInputElement).value;
		query = val;
		scheduleSearch(val, kind);
	}

	function setKind(next: 'all' | 'nixpkgs' | 'flatpak') {
		kind = next;
		scheduleSearch(query, next);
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
		class="fixed inset-0 z-50 flex items-start justify-center bg-black/80 px-4 pt-20"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex max-h-[75vh] w-full max-w-xl flex-col border bg-[#050505]"
			role="dialog"
			aria-modal="true"
			aria-label="Add package"
			tabindex="-1"
			onkeydown={handleKeydown}
		>
			<div class="flex items-center gap-2 border-b bg-black px-3 py-2.5">
				<input
					bind:this={inputEl}
					type="text"
					value={query}
					oninput={handleInput}
					placeholder="Search nixpkgs or flatpak..."
					class="w-full bg-transparent font-mono text-xs text-foreground placeholder:text-muted-foreground outline-none"
				/>
				<Button variant="ghost" size="xs" onclick={onClose}>Esc</Button>
			</div>

			<div class="flex items-center justify-between border-b px-3 py-2">
				<div class="flex items-center gap-1">
					{#each ['all', 'nixpkgs', 'flatpak'] as tab (tab)}
						<button
							type="button"
							class="border px-2 py-0.5 font-mono text-[11px] {kind === tab
								? 'border-foreground bg-secondary text-foreground'
								: 'border-transparent text-muted-foreground hover:text-foreground'}"
							onclick={() => setKind(tab as 'all' | 'nixpkgs' | 'flatpak')}
						>
							{tab}
						</button>
					{/each}
				</div>
				<span class="font-mono text-[11px] text-muted-foreground">
					{#if loading}searching…{:else}{allRows.length} items{/if}
				</span>
			</div>

			{#if errorMsg}
				<div class="border-b border-destructive/40 px-3 py-2 font-mono text-xs text-destructive">
					{errorMsg}
				</div>
			{/if}

			<div class="min-h-0 flex-1 overflow-y-auto">
				{#if allRows.length === 0 && !loading}
					<div class="py-10 text-center font-mono text-xs text-muted-foreground">
						{trimmedQuery === '' && kind === 'nixpkgs' ? 'Type to search nixpkgs.' : 'No matches.'}
					</div>
				{:else}
					{#each allRows as item, i (`${item.source}:${item.name}:${i < customRows.length ? 'c' : 'r'}`)}
						{@const added = isSelected(item)}
						{@const inherited = isInherited(item)}
						{@const isCustom = i < customRows.length}
						<button
							type="button"
							class="flex w-full items-center justify-between gap-3 border-b px-3 py-2 text-left transition-colors {i ===
							activeIndex
								? 'bg-accent'
								: 'hover:bg-accent/60'}"
							onmouseenter={() => (activeIndex = i)}
							onclick={() => toggleItem(item)}
						>
							<div class="min-w-0 flex-1">
								<div class="flex items-center gap-2">
									<span class="truncate font-mono text-xs text-foreground">
										{isCustom ? `+ ${item.name}` : item.name}
									</span>
									<span class="border px-1.5 py-0 font-mono text-[10px] text-muted-foreground">
										{item.source}
									</span>
									{#if item.version}
										<span class="font-mono text-[10px] text-muted-foreground">
											{item.version}
										</span>
									{/if}
								</div>
								{#if item.description}
									<div class="truncate text-[11px] text-muted-foreground">
										{item.description}
									</div>
								{/if}
							</div>

							<div class="shrink-0 font-mono text-[11px]">
								{#if added}
									<span class="border border-emerald-500/40 px-1.5 py-0.5 text-emerald-500">
										Added
									</span>
								{:else if inherited}
									<span class="border px-1.5 py-0.5 text-muted-foreground">
										Group
									</span>
								{:else}
									<span class="text-muted-foreground">Add</span>
								{/if}
							</div>
						</button>
					{/each}
				{/if}
			</div>

			<div class="flex items-center justify-between border-t bg-black px-3 py-1.5 font-mono text-[10px] text-muted-foreground">
				<span>up/down navigate, enter toggle</span>
				<span>esc close</span>
			</div>
		</div>
	</div>
{/if}
