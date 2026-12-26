<script lang="ts">
	import { onMount } from 'svelte';
	import { getKeys, listAuditLogs, listRevokedKeys, unrevokeKey } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { headerState } from '#lib/header.svelte.js';
	import ArrowClockwiseIcon from 'phosphor-svelte/lib/ArrowClockwiseIcon';
	import CheckIcon from 'phosphor-svelte/lib/CheckIcon';
	import CopyIcon from 'phosphor-svelte/lib/CopyIcon';
	import MagnifyingGlassIcon from 'phosphor-svelte/lib/MagnifyingGlassIcon';
	import { formatAuditAction, formatTime } from '#lib/policy.js';
	import type { AuditLogView, RevokedKeyView, SigningKeysView } from '#lib/types.js';

	const headerOwner = Symbol('audit-header');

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
		if (action.includes('rollback')) return 'text-[#e0a038]';
		if (
			action.includes('failed') ||
			action.includes('reject') ||
			action.includes('delete') ||
			action.includes('revoke') ||
			action.includes('blocked')
		) {
			return 'text-[#e05858]';
		}
		if (action.includes('health_ack') || action.includes('built') || action.includes('approve')) {
			return 'text-[#34b87a]';
		}
		return 'text-[#edf1f5]';
	}

	function actionBorderColor(action: string): string {
		if (action.includes('rollback')) return 'border-l-[#e0a038]';
		if (
			action.includes('failed') ||
			action.includes('reject') ||
			action.includes('delete') ||
			action.includes('revoke') ||
			action.includes('blocked')
		) {
			return 'border-l-[#e05858]';
		}
		if (action.includes('health_ack') || action.includes('built') || action.includes('approve')) {
			return 'border-l-[#34b87a]';
		}
		return 'border-l-[#4f80d8]';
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

	$effect(() => {
		headerState.set(headerOwner, {
			crumbs: [{ label: 'Audit', href: '/audit' }],
			badge: String(filtered.length),
			actions: auditActions
		});
	});

	onMount(() => {
		void load();
		return () => headerState.clear(headerOwner);
	});
</script>

{#snippet auditActions()}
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
{/snippet}

<div class="flex min-w-0 flex-1 flex-col">
	{#if errorMsg}
		<div class="border-b border-[#522328] bg-[#1f1012] px-5 py-2 text-xs text-[#e05858]">
			{errorMsg}
		</div>
	{/if}

	<div class="flex-1 space-y-4 p-5">
		{#if showRevoked}
			<section class="overflow-hidden rounded-[3px] border border-[#22262d] bg-[#15181c]">
				<div class="border-b border-[#22262d] bg-[#101215] px-4 py-2 text-xs font-semibold text-[#edf1f5]">
					Revoked keys denylist
				</div>
				{#if revokedKeys.length === 0}
					<div class="py-8 text-center text-xs text-[#7d8794]">No revoked keys</div>
				{:else}
					<Table.Root>
						<Table.Header class="border-b border-[#22262d] bg-[#090a0c]">
							<Table.Row class="hover:bg-transparent">
								<Table.Head class="h-8 px-4 text-[11px] font-medium text-[#7d8794]">Hostname</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#7d8794]">Public key</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#7d8794]">Revoked by</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#7d8794]">Reason</Table.Head>
								<Table.Head class="h-8 text-[11px] font-medium text-[#7d8794]">Time</Table.Head>
								<Table.Head class="h-8 px-4 text-right"></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each revokedKeys as k (k.public_key)}
								<Table.Row class="border-b border-[#22262d] border-l-2 border-l-[#e05858] last:border-b-0">
									<Table.Cell class="px-4 py-2.5 font-mono text-xs font-medium text-[#edf1f5]">
										{k.hostname || k.node_id || '-'}
									</Table.Cell>
									<Table.Cell class="py-2.5 font-mono text-[11px] text-[#7d8794]" title={k.public_key}>
										{k.public_key.slice(0, 16)}...
									</Table.Cell>
									<Table.Cell class="py-2.5 font-mono text-xs text-[#7d8794]">
										{k.revoked_by || '-'}
									</Table.Cell>
									<Table.Cell class="py-2.5 text-xs text-[#7d8794]">
										{k.reason || '-'}
									</Table.Cell>
									<Table.Cell class="whitespace-nowrap py-2.5 font-mono text-[11px] text-[#7d8794]">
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
			<section class="grid divide-y divide-[#22262d] overflow-hidden rounded-[3px] border border-[#22262d] bg-[#15181c] md:grid-cols-2 md:divide-x md:divide-y-0">
				<div class="space-y-2 p-4">
					<div class="flex items-center justify-between">
						<span class="text-xs font-medium text-[#7d8794]">Org signing key (Ed25519)</span>
						<Button variant="ghost" size="xs" onclick={() => copyText('org', keys?.org_signing_pub ?? '')}>
							{#if copiedKey === 'org'}
								<CheckIcon size={12} class="text-[#34b87a]" />
								<span>Copied</span>
							{:else}
								<CopyIcon size={12} />
								<span>Copy</span>
							{/if}
						</Button>
					</div>
					<pre class="overflow-x-auto rounded-[2px] border border-[#22262d] bg-[#060708] px-3 py-2 font-mono text-[11px] text-[#7ebae4]">{keys.org_signing_pub}</pre>
				</div>

				<div class="space-y-2 p-4">
					<div class="flex items-center justify-between">
						<span class="text-xs font-medium text-[#7d8794]">Cache public key</span>
						<Button variant="ghost" size="xs" onclick={() => copyText('cache', keys?.cache_pub ?? '')}>
							{#if copiedKey === 'cache'}
								<CheckIcon size={12} class="text-[#34b87a]" />
								<span>Copied</span>
							{:else}
								<CopyIcon size={12} />
								<span>Copy</span>
							{/if}
						</Button>
					</div>
					<pre class="overflow-x-auto rounded-[2px] border border-[#22262d] bg-[#060708] px-3 py-2 font-mono text-[11px] text-[#7ebae4]">{keys.cache_pub}</pre>
				</div>
			</section>
		{/if}

		<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
			<div class="flex flex-wrap items-center gap-0.5 rounded-[2px] border border-[#22262d] bg-[#101215] p-0.5">
				{#each categories as cat (cat.id)}
					<button
						type="button"
						class="cursor-pointer rounded-[2px] px-2.5 py-1 text-[11px] font-medium {category === cat.id
							? 'bg-[#101b29] text-[#7ebae4]'
							: 'text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]'}"
						onclick={() => (category = cat.id)}
					>
						{cat.label}
					</button>
				{/each}
			</div>

			<div class="relative">
				<MagnifyingGlassIcon size={13} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-[#515a66]" />
				<input
					type="text"
					bind:value={search}
					placeholder="Filter actor, action, target..."
					class="h-7 w-full rounded-[2px] border border-[#323944] bg-[#060708] pr-2.5 pl-8 font-mono text-[11px] text-[#edf1f5] outline-none placeholder:font-sans placeholder:text-[#515a66] focus:border-[#7ebae4] sm:w-64"
				/>
			</div>
		</div>

		{#if filtered.length === 0}
			<div class="rounded-[3px] border border-[#22262d] bg-[#15181c] py-16 text-center text-xs text-[#7d8794]">
				No audit entries
			</div>
		{:else}
			<div class="overflow-x-auto rounded-[3px] border border-[#22262d] bg-[#15181c]">
				<Table.Root>
					<Table.Header class="border-b border-[#22262d] bg-[#101215]">
						<Table.Row class="hover:bg-transparent">
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#7d8794]">Time</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Actor</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Action</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Target</Table.Head>
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#7d8794]">Details</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each filtered as entry (entry.id)}
							<Table.Row class="border-b border-[#22262d] border-l-2 {actionBorderColor(entry.action)} last:border-b-0 hover:bg-[#1b1f25]">
								<Table.Cell class="whitespace-nowrap px-4 py-2.5 font-mono text-[11px] text-[#7d8794]">
									{formatTime(entry.created_at)}
								</Table.Cell>
								<Table.Cell class="py-2.5 font-mono text-[11px] text-[#bcc4ce]">
									{entry.actor.length > 14 ? entry.actor.slice(0, 14) : entry.actor}
								</Table.Cell>
								<Table.Cell class="py-2.5 text-xs font-medium {actionColor(entry.action)}">
									{formatAuditAction(entry.action)}
								</Table.Cell>
								<Table.Cell class="max-w-xs truncate py-2.5 font-mono text-[11px] text-[#bcc4ce]" title={entry.target}>
									{entry.target}
								</Table.Cell>
								<Table.Cell class="max-w-md truncate px-4 py-2.5 font-mono text-[11px] text-[#7d8794]" title={entry.details}>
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
