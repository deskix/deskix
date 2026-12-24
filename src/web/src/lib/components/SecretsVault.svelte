<script lang="ts">
	import { deleteSecret, listSecrets, setSecret } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { formatTime } from '#lib/policy.js';
	import type { SecretMetaView } from '#lib/types.js';

	interface Props {
		scopeType: 'group' | 'node';
		scopeId: string;
		inheritedGroupId?: string;
	}

	let { scopeType, scopeId, inheritedGroupId }: Props = $props();

	let secrets = $state<SecretMetaView[]>([]);
	let inheritedSecrets = $state<SecretMetaView[]>([]);
	let name = $state('');
	let value = $state('');
	let reveal = $state(false);
	let saving = $state(false);
	let deletingId = $state<string | null>(null);
	let errorMsg = $state<string | null>(null);

	const localNames = $derived(new Set(secrets.map((s) => s.name)));

	async function load() {
		try {
			const [own, grp] = await Promise.all([
				listSecrets(scopeType, scopeId),
				scopeType === 'node' && inheritedGroupId
					? listSecrets('group', inheritedGroupId)
					: Promise.resolve([])
			]);
			secrets = own;
			inheritedSecrets = grp;
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load secrets';
		}
	}

	$effect(() => {
		void scopeType;
		void scopeId;
		void inheritedGroupId;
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
	<div class="flex flex-wrap items-center justify-between gap-2 border bg-[#050505] px-3 py-2 font-mono text-[11px] text-muted-foreground">
		<span>RAM tmpfs / 0400 root / never in /nix/store</span>
		<span>write-only</span>
	</div>

	{#if errorMsg}
		<div class="border border-destructive/40 px-3 py-2 font-mono text-xs text-destructive">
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
						<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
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
							<span class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
								Value
							</span>
							<button
								type="button"
								class="font-mono text-[10px] text-muted-foreground hover:text-foreground"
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
				<div class="py-8 text-center font-mono text-xs text-muted-foreground">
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
								<Table.Cell class="font-mono text-xs text-muted-foreground">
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

	{#if inheritedSecrets.length > 0}
		<Card.Root class="shadow-none">
			<Card.Header class="border-b pb-3">
				<Card.Title class="text-sm text-muted-foreground">Inherited Group Secrets</Card.Title>
			</Card.Header>
			<Card.Content class="p-0">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Name</Table.Head>
							<Table.Head>Mount Path</Table.Head>
							<Table.Head>Status</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each inheritedSecrets as s (s.id)}
							<Table.Row>
								<Table.Cell class="font-mono text-xs text-muted-foreground">{s.name}</Table.Cell>
								<Table.Cell class="font-mono text-xs text-muted-foreground">
									/run/deskix-secrets/{s.name}
								</Table.Cell>
								<Table.Cell>
									{#if localNames.has(s.name)}
										<span class="border border-amber-500/40 px-1.5 py-0.5 font-mono text-[10px] text-amber-400">
											overridden
										</span>
									{:else}
										<span class="border px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
											group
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
