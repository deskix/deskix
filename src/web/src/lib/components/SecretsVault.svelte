<script lang="ts">
	import { deleteSecret, listSecrets, setSecret } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { formatTime } from '#lib/policy.js';
	import type { SecretMetaView } from '#lib/types.js';

	interface Props {
		scopeType: 'org' | 'group' | 'node';
		scopeId: string;
		inheritedGroupId?: string;
		includeOrgInherited?: boolean;
	}

	let { scopeType, scopeId, inheritedGroupId, includeOrgInherited = false }: Props = $props();

	let secrets = $state<SecretMetaView[]>([]);
	let orgSecrets = $state<SecretMetaView[]>([]);
	let groupSecrets = $state<SecretMetaView[]>([]);
	let name = $state('');
	let value = $state('');
	let reveal = $state(false);
	let saving = $state(false);
	let deletingId = $state<string | null>(null);
	let errorMsg = $state<string | null>(null);

	const localNames = $derived(new Set(secrets.map((s) => s.name)));
	const groupNames = $derived(new Set(groupSecrets.map((s) => s.name)));

	const inheritedRows = $derived.by(() => {
		const rows: Array<{
			id: string;
			name: string;
			source: 'org' | 'group';
			overridden: boolean;
		}> = [];
		for (const s of groupSecrets) {
			rows.push({
				id: `group:${s.id}`,
				name: s.name,
				source: 'group',
				overridden: localNames.has(s.name)
			});
		}
		for (const s of orgSecrets) {
			rows.push({
				id: `org:${s.id}`,
				name: s.name,
				source: 'org',
				overridden: localNames.has(s.name) || groupNames.has(s.name)
			});
		}
		return rows;
	});

	async function load() {
		try {
			const [own, org, grp] = await Promise.all([
				listSecrets(scopeType, scopeId),
				includeOrgInherited && scopeType !== 'org'
					? listSecrets('org', 'default')
					: Promise.resolve([]),
				scopeType === 'node' && inheritedGroupId
					? listSecrets('group', inheritedGroupId)
					: Promise.resolve([])
			]);
			secrets = own;
			orgSecrets = org;
			groupSecrets = grp;
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load secrets';
		}
	}

	$effect(() => {
		void scopeType;
		void scopeId;
		void inheritedGroupId;
		void includeOrgInherited;
		void load();
	});

	async function handleSubmit(e: Event) {
		e.preventDefault();
		const trimmedName = name.trim();
		if (!trimmedName || !/^[A-Za-z0-9_.-]+$/.test(trimmedName)) {
			errorMsg = 'Name must match [A-Za-z0-9_.-]+';
			return;
		}
		if (!value) {
			errorMsg = 'Secret value required';
			return;
		}
		saving = true;
		errorMsg = null;
		try {
			await setSecret({
				scope_type: scopeType,
				scope_id: scopeId,
				name: trimmedName,
				value
			});
			name = '';
			value = '';
			reveal = false;
			await load();
		} catch (err) {
			errorMsg = err instanceof Error ? err.message : 'failed to save secret';
		} finally {
			saving = false;
		}
	}

	async function handleDelete(item: SecretMetaView) {
		if (!confirm(`Delete secret "${item.name}"?`)) return;
		deletingId = item.id;
		try {
			await deleteSecret(item.id);
			await load();
		} catch (err) {
			errorMsg = err instanceof Error ? err.message : 'failed to delete secret';
		} finally {
			deletingId = null;
		}
	}
</script>

<div class="space-y-4">
	{#if errorMsg}
		<div class="border border-destructive/40 px-3 py-2 text-xs text-destructive">
			{errorMsg}
		</div>
	{/if}

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">Set Secret</Card.Title>
		</Card.Header>
		<Card.Content class="pt-4">
			<form class="space-y-3" onsubmit={handleSubmit}>
				<div class="grid gap-3 sm:grid-cols-2">
					<label class="space-y-1">
						<span class="block text-[11px] uppercase tracking-wider text-muted-foreground">
							Name
						</span>
						<input
							type="text"
							bind:value={name}
							placeholder="wifi_psk"
							class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
						/>
					</label>

					<div class="space-y-1">
						<div class="flex items-center justify-between">
							<span class="text-[11px] uppercase tracking-wider text-muted-foreground">
								Value
							</span>
							<button
								type="button"
								class="text-[10px] text-muted-foreground hover:text-foreground"
								onclick={() => (reveal = !reveal)}
							>
								{reveal ? 'hide' : 'show'}
							</button>
						</div>
						{#if reveal}
							<input
								type="text"
								bind:value={value}
								autocomplete="off"
								placeholder="secret value"
								class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
							/>
						{:else}
							<input
								type="password"
								bind:value={value}
								autocomplete="new-password"
								placeholder="********"
								class="h-8 w-full border bg-black px-2.5 font-mono text-xs outline-none focus:border-ring"
							/>
						{/if}
					</div>
				</div>

				<div class="flex justify-end">
					<Button type="submit" size="sm" disabled={saving}>
						{saving ? 'Saving…' : 'Save Secret'}
					</Button>
				</div>
			</form>
		</Card.Content>
	</Card.Root>

	<Card.Root class="shadow-none">
		<Card.Header class="border-b pb-3">
			<Card.Title class="text-sm">Secrets</Card.Title>
		</Card.Header>
		<Card.Content class="p-0">
			{#if secrets.length === 0}
				<div class="py-8 text-center text-xs text-muted-foreground">
					No secrets configured.
				</div>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Name</Table.Head>
							<Table.Head>Mount Path</Table.Head>
							<Table.Head>Updated</Table.Head>
							<Table.Head class="text-right"></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each secrets as s (s.id)}
							<Table.Row>
								<Table.Cell class="font-mono text-xs">{s.name}</Table.Cell>
								<Table.Cell class="font-mono text-xs text-muted-foreground">
									/run/deskix-secrets/{s.name}
								</Table.Cell>
								<Table.Cell class="text-xs text-muted-foreground">
									{formatTime(s.updated_at)}
								</Table.Cell>
								<Table.Cell class="text-right">
									<Button
										variant="ghost"
										size="xs"
										class="text-muted-foreground hover:text-destructive"
										disabled={deletingId === s.id}
										onclick={() => handleDelete(s)}
									>
										Delete
									</Button>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>

	{#if inheritedRows.length > 0}
		<Card.Root class="shadow-none">
			<Card.Header class="border-b pb-3">
				<Card.Title class="text-sm text-muted-foreground">Inherited Secrets</Card.Title>
			</Card.Header>
			<Card.Content class="p-0">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Name</Table.Head>
							<Table.Head>Mount Path</Table.Head>
							<Table.Head>Source</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each inheritedRows as s (s.id)}
							<Table.Row>
								<Table.Cell class="font-mono text-xs text-muted-foreground">{s.name}</Table.Cell>
								<Table.Cell class="font-mono text-xs text-muted-foreground">
									/run/deskix-secrets/{s.name}
								</Table.Cell>
								<Table.Cell>
									{#if s.overridden}
										<span class="border border-amber-500/40 px-1.5 py-0.5 text-[10px] text-amber-400">
											overridden
										</span>
									{:else}
										<span class="border px-1.5 py-0.5 text-[10px] text-muted-foreground">
											{s.source}
										</span>
									{/if}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</Card.Content>
		</Card.Root>
	{/if}
</div>
