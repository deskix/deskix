<script lang="ts">
	import { onMount } from 'svelte';
	import { evalPolicy, getOrg, updateOrg } from '#lib/api.js';
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { cleanPolicyForSave, clonePolicy } from '#lib/policy.js';
	import type { EvalDiffView, Policy } from '#lib/types.js';

	let activeTab = $state<'policy' | 'secrets' | 'nix'>('policy');

	let savedName = $state('Organization');
	let draftName = $state('Organization');
	let savedPolicy = $state<Policy>({});
	let draftPolicy = $state<Policy>({});
	let savedCustomNix = $state('');
	let draftCustomNix = $state('');
	let savedChannel = $state('nixos-26.05');
	let draftChannel = $state('nixos-26.05');

	let loading = $state(true);
	let saving = $state(false);
	let evaluating = $state(false);
	let evalResult = $state<EvalDiffView | null>(null);
	let evalError = $state<string | null>(null);
	let showPkgSearch = $state(false);
	let errorMsg = $state<string | null>(null);
	let noticeMsg = $state<string | null>(null);
	let noticeTimer: ReturnType<typeof setTimeout> | null = null;

	const isDirty = $derived(
		savedName !== draftName ||
			JSON.stringify(cleanPolicyForSave(savedPolicy)) !==
				JSON.stringify(cleanPolicyForSave(draftPolicy)) ||
			savedCustomNix !== draftCustomNix ||
			savedChannel !== draftChannel
	);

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

	async function load() {
		try {
			const org = await getOrg();
			savedName = org.name || 'Organization';
			draftName = org.name || 'Organization';
			savedPolicy = clonePolicy(org.policy);
			draftPolicy = clonePolicy(org.policy);
			savedCustomNix = org.custom_nix ?? '';
			draftCustomNix = org.custom_nix ?? '';
			savedChannel = org.channel || 'nixos-26.05';
			draftChannel = org.channel || 'nixos-26.05';
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load org settings';
		} finally {
			loading = false;
		}
	}

	async function handleSave() {
		saving = true;
		errorMsg = null;
		clearNotice();
		try {
			const cleaned = cleanPolicyForSave(draftPolicy);
			const nextName = draftName.trim() || 'Organization';
			await updateOrg({
				name: nextName,
				policy: cleaned,
				custom_nix: draftCustomNix,
				channel: draftChannel
			});
			savedName = nextName;
			draftName = nextName;
			savedPolicy = clonePolicy(cleaned);
			draftPolicy = clonePolicy(cleaned);
			savedCustomNix = draftCustomNix;
			savedChannel = draftChannel;
			showNotice('Saved');
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'save failed';
		} finally {
			saving = false;
		}
	}

	async function handleEval() {
		evaluating = true;
		evalError = null;
		evalResult = null;
		try {
			evalResult = await evalPolicy({
				target_type: 'org',
				target_id: 'default',
				policy: cleanPolicyForSave(draftPolicy),
				custom_nix: draftCustomNix,
				channel: draftChannel
			});
		} catch (e) {
			evalError = e instanceof Error ? e.message : 'eval failed';
		} finally {
			evaluating = false;
		}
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

	onMount(() => {
		void load();
		return () => {
			if (noticeTimer) clearTimeout(noticeTimer);
		};
	});
</script>

<svelte:window onkeydown={onGlobalKeydown} />

<div class="space-y-5">
	{#if loading}
		<div class="py-12 text-center text-xs text-muted-foreground">Loading...</div>
	{:else}
		<div class="flex flex-col gap-3 border-b pb-4 sm:flex-row sm:items-center sm:justify-between">
			<div class="space-y-1">
				<div class="flex items-center gap-2">
					<h1 class="text-lg font-semibold tracking-tight">Org</h1>
					{#if isDirty}
						<span class="border border-amber-500/40 px-1.5 py-0 text-[10px] text-amber-400">
							unsaved
						</span>
					{/if}
				</div>
				<div class="font-mono text-[11px] text-muted-foreground">
					{draftName || 'Organization'} / {draftChannel || 'nixos-26.05'}
				</div>
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<Button variant="outline" size="sm" disabled={evaluating} onclick={handleEval}>
					{evaluating ? 'Evaluating...' : 'Eval'}
				</Button>
				<Button size="sm" disabled={saving || !isDirty} onclick={handleSave}>
					{saving ? 'Saving...' : 'Save'}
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

		{#if evalError || evalResult}
			<Card.Root class="shadow-none">
				<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
					<div class="flex items-center gap-2">
						<Card.Title class="text-sm">Nix Eval</Card.Title>
						{#if evalError || (evalResult && evalResult.errors.length > 0)}
							<span class="border border-red-500/40 px-1.5 py-0 text-[10px] text-red-500">
								Error
							</span>
						{:else}
							<span class="border border-emerald-500/40 px-1.5 py-0 text-[10px] text-emerald-500">
								Eval OK
							</span>
						{/if}
					</div>
					<Button
						variant="ghost"
						size="xs"
						onclick={() => {
							evalResult = null;
							evalError = null;
						}}
					>
						Close
					</Button>
				</Card.Header>
				<Card.Content class="pt-4">
					{#if evalError}
						<div class="font-mono text-xs text-red-500">{evalError}</div>
					{:else if evalResult && evalResult.errors.length > 0}
						<div class="space-y-1">
							{#each evalResult.errors as err, idx (idx)}
								<div class="font-mono text-xs text-red-500">{err}</div>
							{/each}
						</div>
					{:else if evalResult}
						<div class="grid grid-cols-2 gap-x-4 gap-y-1.5 font-mono text-xs sm:grid-cols-4">
							<span class="text-muted-foreground">packages</span>
							<span>{evalResult.apps.length}</span>
							<span class="text-muted-foreground">ssh</span>
							<span>{evalResult.ssh_enabled ? 'enabled' : 'disabled'}</span>
							<span class="text-muted-foreground">tcp ports</span>
							<span>{evalResult.tcp_ports.join(', ') || 'none'}</span>
							<span class="text-muted-foreground">udp ports</span>
							<span>{evalResult.udp_ports.join(', ') || 'none'}</span>
							<span class="text-muted-foreground">gc</span>
							<span>{evalResult.gc_options || '-'}</span>
							<span class="text-muted-foreground">boot limit</span>
							<span>{evalResult.configuration_limit}</span>
						</div>
					{/if}
				</Card.Content>
			</Card.Root>
		{/if}

		<div class="flex items-center gap-1 border-b">
			{#each [
				{ id: 'policy', label: 'Settings' },
				{ id: 'secrets', label: 'Secrets' },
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
				targetType="org"
				policy={draftPolicy}
				orgName={draftName}
				channel={draftChannel}
				onOrgNameChange={(n) => (draftName = n)}
				onPolicyChange={(next) => (draftPolicy = next)}
				onChannelChange={(ch) => (draftChannel = ch)}
				onOpenPackageSearch={() => (showPkgSearch = true)}
			/>
		{:else if activeTab === 'secrets'}
			<SecretsVault scopeType="org" scopeId="default" />
		{:else if activeTab === 'nix'}
			<RawNixEditor
				customTitle="org-custom.nix"
				customNix={draftCustomNix}
				onCustomNixChange={(next) => (draftCustomNix = next)}
			/>
		{/if}

		<PackageSearchModal
			open={showPkgSearch}
			selectedApps={draftPolicy.apps ?? []}
			selectedFlatpaks={draftPolicy.flatpaks ?? []}
			channel={draftChannel}
			onAddApp={addApp}
			onRemoveApp={removeApp}
			onAddFlatpak={addFlatpak}
			onRemoveFlatpak={removeFlatpak}
			onClose={() => (showPkgSearch = false)}
		/>
	{/if}
</div>
