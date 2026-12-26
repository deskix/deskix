<script lang="ts">
	import { onMount } from 'svelte';
	import { evalPolicy, getOrg, updateOrg } from '#lib/api.js';
	import PackageSearchModal from '#lib/components/PackageSearchModal.svelte';
	import PolicyEditor from '#lib/components/PolicyEditor.svelte';
	import RawNixEditor from '#lib/components/RawNixEditor.svelte';
	import SecretsVault from '#lib/components/SecretsVault.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import CodeIcon from 'phosphor-svelte/lib/CodeIcon';
	import KeyIcon from 'phosphor-svelte/lib/KeyIcon';
	import SlidersHorizontalIcon from 'phosphor-svelte/lib/SlidersHorizontalIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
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

<div class="flex flex-1 flex-col">
	{#if loading}
		<div class="py-16 text-center text-xs text-[#869ab2]">Loading...</div>
	{:else}
		{@const basePkgCount = (draftPolicy.apps?.length ?? 0) + (draftPolicy.flatpaks?.length ?? 0)}
		<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a]/70 px-5 py-2.5">
			<div class="flex flex-wrap items-center gap-2.5">
				<h1 class="font-sans text-sm font-semibold text-[#eaf0f6]">Organization</h1>
				{#if isDirty}
					<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
						Unsaved
					</span>
				{/if}
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<Button variant="outline" size="xs" disabled={evaluating} onclick={handleEval}>
					{evaluating ? 'Evaluating...' : 'Eval'}
				</Button>
				<Button size="xs" disabled={saving || !isDirty} onclick={handleSave}>
					{saving ? 'Saving...' : 'Save'}
				</Button>
			</div>
		</div>

		<div class="flex flex-wrap items-center gap-x-6 gap-y-2 border-b border-[#202938] bg-[#0f131a] px-5 py-2 text-xs">
			<div class="flex items-center gap-2">
				<span class="text-[#8392a5]">Name</span>
				<span class="font-medium text-[#eaf0f6]">{draftName || 'Organization'}</span>
			</div>
			<div class="flex items-center gap-2">
				<span class="text-[#8392a5]">Channel</span>
				<code class="rounded-[3px] border border-[#2a4a73] bg-[#132338] px-1.5 py-0.5 font-mono text-[10px] text-[#7ebae4]">
					{draftChannel || 'nixos-26.05'}
				</code>
			</div>
			<div class="flex items-center gap-2">
				<span class="text-[#8392a5]">Base packages</span>
				<span class="font-mono text-[#eaf0f6]">{basePkgCount}</span>
			</div>
			<div class="text-[11px] text-[#8392a5] sm:ml-auto">Applies to all groups &amp; nodes</div>
		</div>

		{#if errorMsg}
			<div class="border-b border-[#59262c] bg-[#221114] px-5 py-2 text-xs text-[#df5a5a]">
				{errorMsg}
			</div>
		{/if}
		{#if noticeMsg}
			<div class="flex items-center justify-between gap-3 border-b border-[#1f4b37] bg-[#0c1f17] px-5 py-2 text-xs text-[#38b27a]">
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

		{#if evalError || evalResult}
			<section class="border-b border-[#202938] bg-[#080a0e]">
				<div class="flex items-center justify-between border-b border-[#202938] px-5 py-2">
					<div class="flex items-center gap-2 text-xs font-medium">
						<span class="text-[#8392a5]">Nix Eval</span>
						{#if evalError || (evalResult && evalResult.errors.length > 0)}
							<span class="rounded-[3px] border border-[#59262c] bg-[#221114] px-1.5 py-0.5 text-[10px] text-[#df5a5a]">
								Error
							</span>
						{:else}
							<span class="rounded-[3px] border border-[#1f4b37] bg-[#0c1f17] px-1.5 py-0.5 text-[10px] text-[#38b27a]">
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
				</div>
				<div class="px-5 py-3">
					{#if evalError}
						<div class="font-mono text-xs text-[#df5a5a]">{evalError}</div>
					{:else if evalResult && evalResult.errors.length > 0}
						<div class="space-y-1">
							{#each evalResult.errors as err, idx (idx)}
								<div class="font-mono text-xs text-[#df5a5a]">{err}</div>
							{/each}
						</div>
					{:else if evalResult}
						<div class="grid grid-cols-2 gap-x-6 gap-y-2 text-xs sm:grid-cols-6">
							<div>
								<span class="block text-[11px] text-[#8392a5]">Packages</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.apps.length}</span>
							</div>
							<div>
								<span class="block text-[11px] text-[#8392a5]">SSH</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.ssh_enabled ? 'on' : 'off'}</span>
							</div>
							<div>
								<span class="block text-[11px] text-[#8392a5]">TCP</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.tcp_ports.join(', ') || 'none'}</span>
							</div>
							<div>
								<span class="block text-[11px] text-[#8392a5]">UDP</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.udp_ports.join(', ') || 'none'}</span>
							</div>
							<div>
								<span class="block text-[11px] text-[#8392a5]">GC</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.gc_options || '-'}</span>
							</div>
							<div>
								<span class="block text-[11px] text-[#8392a5]">Boot limit</span>
								<span class="font-mono text-[#eaf0f6]">{evalResult.configuration_limit}</span>
							</div>
						</div>
					{/if}
				</div>
			</section>
		{/if}

		<nav class="flex items-center gap-1 overflow-x-auto border-b border-[#202938] bg-[#0f131a] px-5">
			<button
				type="button"
				class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'policy'
					? 'border-[#7ebae4] text-[#eaf0f6]'
					: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
				onclick={() => (activeTab = 'policy')}
			>
				<SlidersHorizontalIcon size={13} />
				<span>Settings</span>
			</button>
			<button
				type="button"
				class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'secrets'
					? 'border-[#7ebae4] text-[#eaf0f6]'
					: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
				onclick={() => (activeTab = 'secrets')}
			>
				<KeyIcon size={13} />
				<span>Secrets</span>
			</button>
			<button
				type="button"
				class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-xs font-medium {activeTab === 'nix'
					? 'border-[#7ebae4] text-[#eaf0f6]'
					: 'border-transparent text-[#8392a5] hover:text-[#eaf0f6]'}"
				onclick={() => (activeTab = 'nix')}
			>
				<CodeIcon size={13} />
				<span>Custom Nix</span>
			</button>
		</nav>

		<div class="flex-1">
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
		</div>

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
