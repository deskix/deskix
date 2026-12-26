<script lang="ts">
	import { deleteSecret, listSecrets, setSecret } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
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

<div class="space-y-4 p-5">
	{#if errorMsg}
		<div class="rounded-[3px] border border-[#59262c] bg-[#221114] px-4 py-2 text-xs text-[#df5a5a]">
			{errorMsg}
		</div>
	{/if}

	<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
		<div class="flex flex-wrap items-center justify-between gap-2 border-b border-[#202938] bg-[#0f131a] px-4 py-2.5">
			<h2 class="text-xs font-semibold text-[#eaf0f6]">Add secret</h2>
			<span class="rounded-[3px] border border-[#2a4a73] bg-[#132338] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]">
				RAM tmpfs /run/deskix-secrets/
			</span>
		</div>

		<form class="space-y-4 p-4" onsubmit={handleSubmit}>
			<div class="grid gap-4 sm:grid-cols-2">
				<label class="space-y-1">
					<span class="block text-[11px] text-[#8392a5]">Name</span>
					<input
						type="text"
						bind:value={name}
						placeholder="wifi_psk"
						class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
					/>
				</label>

				<div class="space-y-1">
					<div class="flex items-center justify-between">
						<span class="text-[11px] text-[#8392a5]">Value</span>
						<button
							type="button"
							class="cursor-pointer text-[11px] text-[#8392a5] hover:text-[#7ebae4]"
							onclick={() => (reveal = !reveal)}
						>
							{reveal ? 'Hide' : 'Show'}
						</button>
					</div>
					{#if reveal}
						<input
							type="text"
							bind:value={value}
							autocomplete="off"
							placeholder="secret value"
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
						/>
					{:else}
						<input
							type="password"
							bind:value={value}
							autocomplete="new-password"
							placeholder="********"
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
						/>
					{/if}
				</div>
			</div>

			<div class="flex justify-end">
				<Button type="submit" size="sm" disabled={saving}>
					{saving ? 'Saving...' : 'Save secret'}
				</Button>
			</div>
		</form>
	</section>

	<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
		<div class="border-b border-[#202938] bg-[#0f131a] px-4 py-2.5 text-xs font-semibold text-[#eaf0f6]">
			Active secrets ({secrets.length})
		</div>
		{#if secrets.length === 0}
			<div class="py-10 text-center text-xs text-[#556477]">No secrets configured</div>
		{:else}
			<Table.Root>
				<Table.Header class="border-b border-[#202938] bg-[#0b0e13]">
					<Table.Row class="hover:bg-transparent">
						<Table.Head class="h-8 px-4 text-[11px] font-medium text-[#8392a5]">Name</Table.Head>
						<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Mount path</Table.Head>
						<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Updated</Table.Head>
						<Table.Head class="h-8 px-4 text-right"></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each secrets as s (s.id)}
						<Table.Row class="border-b border-[#202938] last:border-b-0 hover:bg-[#1a212e]">
							<Table.Cell class="px-4 py-2.5 font-mono text-xs text-[#eaf0f6]">{s.name}</Table.Cell>
							<Table.Cell class="py-2.5 font-mono text-xs text-[#7ebae4]">
								/run/deskix-secrets/{s.name}
							</Table.Cell>
							<Table.Cell class="py-2.5 font-mono text-[11px] text-[#8392a5]">
								{formatTime(s.updated_at)}
							</Table.Cell>
							<Table.Cell class="px-4 py-2.5 text-right">
								<Button
									variant="ghost"
									size="xs"
									class="hover:text-[#df5a5a]"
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
	</section>

	{#if inheritedRows.length > 0}
		<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
			<div class="border-b border-[#202938] bg-[#0f131a] px-4 py-2.5 text-xs font-semibold text-[#eaf0f6]">
				Inherited secrets ({inheritedRows.length})
			</div>
			<Table.Root>
				<Table.Header class="border-b border-[#202938] bg-[#0b0e13]">
					<Table.Row class="hover:bg-transparent">
						<Table.Head class="h-8 px-4 text-[11px] font-medium text-[#8392a5]">Name</Table.Head>
						<Table.Head class="h-8 text-[11px] font-medium text-[#8392a5]">Mount path</Table.Head>
						<Table.Head class="h-8 px-4 text-[11px] font-medium text-[#8392a5]">Source</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each inheritedRows as s (s.id)}
						<Table.Row class="border-b border-[#202938] last:border-b-0">
							<Table.Cell class="px-4 py-2.5 font-mono text-xs text-[#8392a5]">{s.name}</Table.Cell>
							<Table.Cell class="py-2.5 font-mono text-xs text-[#556477]">
								/run/deskix-secrets/{s.name}
							</Table.Cell>
							<Table.Cell class="px-4 py-2.5">
								{#if s.overridden}
									<span class="rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-1.5 py-0.5 text-[10px] font-medium text-[#d99b38]">
										Overridden
									</span>
								{:else}
									<span class="inline-flex items-center gap-1 rounded-[3px] border px-1.5 py-0.5 text-[10px] {s.source === 'org' ? 'border-[#2c4673] bg-[#0e192b] text-[#9eb5d9]' : 'border-[#2a4a73] bg-[#0f1f33] text-[#8fc4e8]'}">
										{s.source}
									</span>
								{/if}
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</section>
	{/if}
</div>
