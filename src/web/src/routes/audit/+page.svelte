<script lang="ts">
	import { onMount } from 'svelte';
	import { getKeys, listAuditLogs, listRevokedKeys, unrevokeKey } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import ArrowClockwiseIcon from 'phosphor-svelte/lib/ArrowClockwiseIcon';
	import CheckIcon from 'phosphor-svelte/lib/CheckIcon';
	import CopyIcon from 'phosphor-svelte/lib/CopyIcon';
	import MagnifyingGlassIcon from 'phosphor-svelte/lib/MagnifyingGlassIcon';
	import { formatAuditAction, formatTime } from '#lib/policy.js';
	import type { AuditLogView, RevokedKeyView, SigningKeysView } from '#lib/types.js';

	let logs = $state<AuditLogView[]>([]);
	let revokedKeys = $state<RevokedKeyView[]>([]);
	let keys = $state<SigningKeysView | null>(null);
	let showKeys = $state(false);
	let showRevoked = $state(false);
	let unrevokingKey = $state<string | null>(null);
	let copiedKey = $state<string | null>(null);
	let search = $state('');
	let category = $state<'all' | 'bind' | 'policy' | 'deploy' | 'rollback' | 'secret' | 'group'>('all');
	let errorMsg = $state<string | null>(null);

	const categories = [
		{ id: 'all', label: 'All' },
		{ id: 'bind', label: 'Bind' },
		{ id: 'policy', label: 'Settings' },
		{ id: 'deploy', label: 'Deploy' },
		{ id: 'rollback', label: 'Rollback' },
		{ id: 'secret', label: 'Secrets' },
		{ id: 'group', label: 'Groups' }
	] as const;

	const filtered = $derived.by(() => {
		const q = search.trim().toLowerCase();
		return logs.filter((entry) => {
			if (category !== 'all') {
				const act = entry.action.toLowerCase();
				if (category === 'bind' && !act.includes('bind') && !act.includes('revoke') && !act.includes('delete')) return false;
				if (category === 'policy' && !act.includes('policy') && !act.startsWith('org.')) return false;
				if (category === 'deploy' && !act.includes('deploy') && !act.includes('build') && !act.includes('health_ack')) return false;
				if (category === 'rollback' && !act.includes('rollback')) return false;
				if (category === 'secret' && !act.includes('secret')) return false;
				if (category === 'group' && !act.includes('group')) return false;
			}
			if (!q) return true;
			return (
				entry.actor.toLowerCase().includes(q) ||
				entry.action.toLowerCase().includes(q) ||
				formatAuditAction(entry.action).toLowerCase().includes(q) ||
				entry.target.toLowerCase().includes(q) ||
				entry.details.toLowerCase().includes(q)
			);
		});
	});

	function actionColor(action: string): string {
		if (action.includes('rollback')) return 'text-[#d99b38]';
		if (
			action.includes('failed') ||
			action.includes('reject') ||
			action.includes('delete') ||
			action.includes('revoke') ||
			action.includes('blocked')
		) {
			return 'text-[#df5a5a]';
		}
		if (action.includes('health_ack') || action.includes('built') || action.includes('approve')) {
			return 'text-[#38b27a]';
		}
		return 'text-[#eaf0f6]';
	}

	function actionBorderColor(action: string): string {
		if (action.includes('rollback')) return 'border-l-[#d99b38]';
		if (
			action.includes('failed') ||
			action.includes('reject') ||
			action.includes('delete') ||
			action.includes('revoke') ||
			action.includes('blocked')
		) {
			return 'border-l-[#df5a5a]';
		}
		if (action.includes('health_ack') || action.includes('built') || action.includes('approve')) {
			return 'border-l-[#38b27a]';
		}
		return 'border-l-[#5277c3]';
	}

	async function load() {
		try {
			const [auditData, keyData, revData] = await Promise.all([
				listAuditLogs(),
				getKeys(),
				listRevokedKeys()
			]);
			logs = auditData;
			keys = keyData;
			revokedKeys = revData;
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load audit logs';
		}
	}

	async function handleUnrevoke(item: RevokedKeyView) {
		if (!confirm(`Allow key for "${item.hostname || item.node_id}" to re-bind?`)) return;
		unrevokingKey = item.public_key;
		try {
			await unrevokeKey(item.public_key);
			await load();
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to allow re-bind';
		} finally {
			unrevokingKey = null;
		}
	}

	async function copyText(label: string, text: string) {
		try {
			await navigator.clipboard.writeText(text);
			copiedKey = label;
			setTimeout(() => {
				if (copiedKey === label) copiedKey = null;
			}, 1500);
		} catch {
			// clipboard unavailable
		}
	}

	onMount(() => {
		void load();
	});
</script>

<div class="flex flex-1 flex-col">
	<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a]/70 px-5 py-2.5">
		<div class="flex items-center gap-2.5">
			<h1 class="font-sans text-sm font-semibold text-[#eaf0f6]">Audit</h1>
			<span class="rounded-[3px] border border-[#202938] bg-[#141923] px-1.5 py-0 font-mono text-[10px] text-[#8392a5]">
				{filtered.length}
			</span>
		</div>

		<div class="flex flex-wrap items-center gap-2">
			<Button variant={showRevoked ? 'secondary' : 'outline'} size="xs" onclick={() => (showRevoked = !showRevoked)}>
				{showRevoked
					? 'Hide revoked'
					: revokedKeys.length > 0
						? `Revoked (${revokedKeys.length})`
						: 'Revoked keys'}
			</Button>
			<Button variant={showKeys ? 'secondary' : 'outline'} size="xs" onclick={() => (showKeys = !showKeys)}>
				{showKeys ? 'Hide keys' : 'Signing keys'}
			</Button>
			<Button variant="outline" size="xs" onclick={load}>
				<ArrowClockwiseIcon size={12} />
				<span>Refresh</span>
			</Button>
		</div>
	</div>

	{#if errorMsg}
		<div class="border-b border-[#59262c] bg-[#221114] px-5 py-2 text-xs text-[#df5a5a]">
			{errorMsg}
		</div>
	{/if}

	<div class="flex-1 space-y-4 p-5">
		{#if showRevoked}
			<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
				<div class="border-b border-[#202938] bg-[#0f131a] px-4 py-2 text-xs font-semibold text-[#eaf0f6]">
					Revoked keys denylist
				</div>
				{#if revokedKeys.length === 0}
					<div class="py-8 text-center text-xs text-[#8392a5]">No revoked keys</div>
				{:else}
					<Table.Root>
						<Table.Header class="border-b border-[#202938] bg-[#0b0e13]">
							<Table.Row class="hover:bg-transparent">
								<Table.Head class="h-8 px-4 text-[11px] font-medium text-[#8392a5]">Hostname</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Public key</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Revoked by</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Reason</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Time</Table.Head>
								<Table.Head class="h-8 px-4 text-right"></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each revokedKeys as k (k.public_key)}
								<Table.Row class="border-b border-[#202938] border-l-2 border-l-[#df5a5a] last:border-b-0">
									<Table.Cell class="px-4 py-2.5 font-mono text-xs font-medium text-[#eaf0f6]">
										{k.hostname || k.node_id || '-'}
									</Table.Cell>
									<Table.Cell class="py-2.5 font-mono text-[11px] text-[#8392a5]" title={k.public_key}>
										{k.public_key.slice(0, 16)}...
									</Table.Cell>
									<Table.Cell class="py-2.5 font-mono text-xs text-[#8392a5]">
										{k.revoked_by || '-'}
									</Table.Cell>
									<Table.Cell class="py-2.5 text-xs text-[#8392a5]">
										{k.reason || '-'}
									</Table.Cell>
									<Table.Cell class="whitespace-nowrap py-2.5 font-mono text-[11px] text-[#8392a5]">
										{formatTime(k.revoked_at)}
									</Table.Cell>
									<Table.Cell class="px-4 py-2.5 text-right">
										<Button
											variant="outline"
											size="xs"
											disabled={unrevokingKey === k.public_key}
											onclick={() => handleUnrevoke(k)}
										>
											Allow re-bind
										</Button>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				{/if}
			</section>
		{/if}

		{#if showKeys && keys}
			<section class="grid gap-4 md:grid-cols-2">
				<div class="space-y-2 rounded-[4px] border border-[#202938] bg-[#141923] p-4">
					<div class="flex items-center justify-between">
						<span class="text-xs font-medium text-[#8392a5]">Org signing key (Ed25519)</span>
						<Button variant="ghost" size="xs" onclick={() => copyText('org', keys?.org_signing_pub ?? '')}>
							{#if copiedKey === 'org'}
								<CheckIcon size={12} class="text-[#38b27a]" />
								<span>Copied</span>
							{:else}
								<CopyIcon size={12} />
								<span>Copy</span>
							{/if}
						</Button>
					</div>
					<pre class="overflow-x-auto rounded-[3px] border border-[#202938] bg-[#080a0e] px-3 py-2 font-mono text-[11px] text-[#7ebae4]">{keys.org_signing_pub}</pre>
				</div>

				<div class="space-y-2 rounded-[4px] border border-[#202938] bg-[#141923] p-4">
					<div class="flex items-center justify-between">
						<span class="text-xs font-medium text-[#8392a5]">Cache public key</span>
						<Button variant="ghost" size="xs" onclick={() => copyText('cache', keys?.cache_pub ?? '')}>
							{#if copiedKey === 'cache'}
								<CheckIcon size={12} class="text-[#38b27a]" />
								<span>Copied</span>
							{:else}
								<CopyIcon size={12} />
								<span>Copy</span>
							{/if}
						</Button>
					</div>
					<pre class="overflow-x-auto rounded-[3px] border border-[#202938] bg-[#080a0e] px-3 py-2 font-mono text-[11px] text-[#7ebae4]">{keys.cache_pub}</pre>
				</div>
			</section>
		{/if}

		<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
			<div class="flex flex-wrap items-center gap-0.5 rounded-[3px] border border-[#202938] bg-[#0f131a] p-0.5">
				{#each categories as cat (cat.id)}
					<button
						type="button"
						class="cursor-pointer rounded-[2px] px-2.5 py-1 text-[11px] font-medium {category === cat.id
							? 'bg-[#132338] text-[#7ebae4]'
							: 'text-[#8392a5] hover:bg-[#1a212e] hover:text-[#eaf0f6]'}"
						onclick={() => (category = cat.id)}
					>
						{cat.label}
					</button>
				{/each}
			</div>

			<div class="relative">
				<MagnifyingGlassIcon size={13} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-[#556477]" />
				<input
					type="text"
					bind:value={search}
					placeholder="Filter actor, action, target..."
					class="h-7 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] pr-2.5 pl-8 font-mono text-[11px] text-[#eaf0f6] outline-none placeholder:font-sans placeholder:text-[#556477] focus:border-[#7ebae4] sm:w-64"
				/>
			</div>
		</div>

		{#if filtered.length === 0}
			<div class="rounded-[4px] border border-[#202938] bg-[#141923] py-16 text-center text-xs text-[#8392a5]">
				No audit entries
			</div>
		{:else}
			<div class="overflow-x-auto rounded-[4px] border border-[#202938] bg-[#141923]">
				<Table.Root>
					<Table.Header class="border-b border-[#202938] bg-[#0f131a]">
						<Table.Row class="hover:bg-transparent">
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#8392a5]">Time</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Actor</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Action</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Target</Table.Head>
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#8392a5]">Details</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each filtered as entry (entry.id)}
							<Table.Row class="border-b border-[#202938] border-l-2 {actionBorderColor(entry.action)} last:border-b-0 hover:bg-[#1a212e]">
								<Table.Cell class="whitespace-nowrap px-4 py-2.5 font-mono text-[11px] text-[#8392a5]">
									{formatTime(entry.created_at)}
								</Table.Cell>
								<Table.Cell class="py-2.5 font-mono text-[11px] text-[#c2cedb]">
									{entry.actor.length > 14 ? entry.actor.slice(0, 14) : entry.actor}
								</Table.Cell>
								<Table.Cell class="py-2.5 text-xs font-medium {actionColor(entry.action)}">
									{formatAuditAction(entry.action)}
								</Table.Cell>
								<Table.Cell class="max-w-xs truncate py-2.5 font-mono text-[11px] text-[#c2cedb]" title={entry.target}>
									{entry.target}
								</Table.Cell>
								<Table.Cell class="max-w-md truncate px-4 py-2.5 font-mono text-[11px] text-[#8392a5]" title={entry.details}>
									{entry.details || '-'}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</div>
		{/if}
	</div>
</div>
