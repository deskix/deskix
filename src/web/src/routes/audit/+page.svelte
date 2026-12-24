<script lang="ts">
	import { onMount } from 'svelte';
	import { getKeys, listAuditLogs, listRevokedKeys, unrevokeKey } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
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
		if (action.includes('rollback')) return 'text-amber-400';
		if (
			action.includes('failed') ||
			action.includes('reject') ||
			action.includes('delete') ||
			action.includes('revoke') ||
			action.includes('blocked')
		) {
			return 'text-red-500';
		}
		if (action.includes('health_ack') || action.includes('built') || action.includes('approve')) {
			return 'text-emerald-500';
		}
		return 'text-foreground';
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

<div class="space-y-5">
	<div class="flex flex-wrap items-center justify-between gap-3">
		<h1 class="text-lg font-semibold tracking-tight">Audit Log</h1>
		<div class="flex items-center gap-2">
			<Button variant="outline" size="sm" onclick={() => (showRevoked = !showRevoked)}>
				{showRevoked
					? 'Hide Revoked'
					: revokedKeys.length > 0
						? `Revoked Keys (${revokedKeys.length})`
						: 'Revoked Keys'}
			</Button>
			<Button variant="outline" size="sm" onclick={() => (showKeys = !showKeys)}>
				{showKeys ? 'Hide Keys' : 'Signing Keys'}
			</Button>
			<Button variant="outline" size="sm" onclick={load}>Refresh</Button>
		</div>
	</div>

	{#if errorMsg}
		<div class="border border-destructive/40 px-4 py-3 text-xs text-destructive">
			{errorMsg}
		</div>
	{/if}

	{#if showRevoked}
		<Card.Root class="shadow-none">
			<Card.Header class="border-b pb-3">
				<Card.Title class="text-sm">Revoked Keys</Card.Title>
			</Card.Header>
			<Card.Content class="p-0">
				{#if revokedKeys.length === 0}
					<div class="py-8 text-center text-xs text-muted-foreground">
						No revoked keys.
					</div>
				{:else}
					<Table.Root>
						<Table.Header>
							<Table.Row>
								<Table.Head>Hostname</Table.Head>
								<Table.Head>Public Key</Table.Head>
								<Table.Head>Revoked By</Table.Head>
								<Table.Head>Reason</Table.Head>
								<Table.Head>Time</Table.Head>
								<Table.Head class="text-right"></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each revokedKeys as k (k.public_key)}
								<Table.Row>
									<Table.Cell class="text-xs font-medium">
										{k.hostname || k.node_id || '-'}
									</Table.Cell>
									<Table.Cell class="font-mono text-[11px] text-muted-foreground" title={k.public_key}>
										{k.public_key.slice(0, 16)}...
									</Table.Cell>
									<Table.Cell class="text-xs text-muted-foreground">
										{k.revoked_by || '-'}
									</Table.Cell>
									<Table.Cell class="text-xs text-muted-foreground">
										{k.reason || '-'}
									</Table.Cell>
									<Table.Cell class="whitespace-nowrap font-mono text-[11px] text-muted-foreground">
										{formatTime(k.revoked_at)}
									</Table.Cell>
									<Table.Cell class="text-right">
										<Button
											variant="outline"
											size="xs"
											disabled={unrevokingKey === k.public_key}
											onclick={() => handleUnrevoke(k)}
										>
											Allow Re-bind
										</Button>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				{/if}
			</Card.Content>
		</Card.Root>
	{/if}

	{#if showKeys && keys}
		<Card.Root class="shadow-none">
			<Card.Header class="border-b pb-3">
				<Card.Title class="text-sm">Signing Keys</Card.Title>
			</Card.Header>
			<Card.Content class="space-y-3 pt-4 text-xs">
				<div class="space-y-1">
					<div class="flex items-center justify-between">
						<span class="text-[11px] uppercase text-muted-foreground">Org Signing Key</span>
						<Button
							variant="ghost"
							size="xs"
							onclick={() => copyText('org', keys?.org_signing_pub ?? '')}
						>
							{copiedKey === 'org' ? 'Copied' : 'Copy'}
						</Button>
					</div>
					<pre class="overflow-x-auto border bg-black px-3 py-2 font-mono text-neutral-300">{keys.org_signing_pub}</pre>
				</div>
				<div class="space-y-1">
					<div class="flex items-center justify-between">
						<span class="text-[11px] uppercase text-muted-foreground">Cache Public Key</span>
						<Button
							variant="ghost"
							size="xs"
							onclick={() => copyText('cache', keys?.cache_pub ?? '')}
						>
							{copiedKey === 'cache' ? 'Copied' : 'Copy'}
						</Button>
					</div>
					<pre class="overflow-x-auto border bg-black px-3 py-2 font-mono text-neutral-300">{keys.cache_pub}</pre>
				</div>
			</Card.Content>
		</Card.Root>
	{/if}

	<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
		<div class="flex flex-wrap items-center gap-1">
			{#each categories as cat (cat.id)}
				<button
					type="button"
					class="border px-2.5 py-1 text-[11px] {category === cat.id
						? 'border-foreground bg-secondary text-foreground'
						: 'border-transparent text-muted-foreground hover:text-foreground'}"
					onclick={() => (category = cat.id)}
				>
					{cat.label}
				</button>
			{/each}
		</div>

		<input
			type="text"
			bind:value={search}
			placeholder="Filter actor, action, target…"
			class="h-8 w-full border bg-black px-2.5 text-xs outline-none focus:border-ring sm:w-64"
		/>
	</div>

	<Card.Root class="shadow-none">
		<Card.Content class="p-0">
			{#if filtered.length === 0}
				<div class="py-10 text-center text-xs text-muted-foreground">
					No audit entries.
				</div>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Time</Table.Head>
							<Table.Head>Actor</Table.Head>
							<Table.Head>Action</Table.Head>
							<Table.Head>Target</Table.Head>
							<Table.Head>Details</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each filtered as entry (entry.id)}
							<Table.Row>
								<Table.Cell class="whitespace-nowrap font-mono text-[11px] text-muted-foreground">
									{formatTime(entry.created_at)}
								</Table.Cell>
								<Table.Cell class="text-xs text-muted-foreground">
									{entry.actor.length > 12 ? entry.actor.slice(0, 12) : entry.actor}
								</Table.Cell>
								<Table.Cell class="text-xs {actionColor(entry.action)}">
									{formatAuditAction(entry.action)}
								</Table.Cell>
								<Table.Cell class="max-w-xs truncate font-mono text-[11px] text-neutral-300" title={entry.target}>
									{entry.target}
								</Table.Cell>
								<Table.Cell class="max-w-md truncate font-mono text-[11px] text-muted-foreground" title={entry.details}>
									{entry.details || '-'}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>
</div>
