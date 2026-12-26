<script lang="ts">
	import { onMount } from 'svelte';
	import { createGroup, getOrg, listGroups, listNodes } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import MeterBar from '#lib/components/MeterBar.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import PlusIcon from 'phosphor-svelte/lib/PlusIcon';
	import type { GroupView, NodeView } from '#lib/types.js';

	let groups = $state<GroupView[]>([]);
	let nodes = $state<NodeView[]>([]);
	let orgChannel = $state('nixos-26.05');
	let showCreate = $state(false);
	let newName = $state('');
	let newChannel = $state('');
	let creating = $state(false);
	let errorMsg = $state<string | null>(null);

	function nodeStats(groupId: string): { total: number; online: number } {
		const matched = nodes.filter((n) => n.group_id === groupId);
		return {
			total: matched.length,
			online: matched.filter((n) => n.status === 'online').length
		};
	}

	async function load() {
		try {
			const [gList, nList, org] = await Promise.all([listGroups(), listNodes(), getOrg()]);
			groups = gList;
			nodes = nList;
			orgChannel = org.channel || 'nixos-26.05';
			errorMsg = null;
		} catch (e) {
			errorMsg = e instanceof Error ? e.message : 'failed to load groups';
		}
	}

	async function handleCreate(e: Event) {
		e.preventDefault();
		const name = newName.trim();
		if (!name) return;
		creating = true;
		errorMsg = null;
		try {
			await createGroup(name, newChannel);
			newName = '';
			newChannel = '';
			showCreate = false;
			await load();
		} catch (err) {
			errorMsg = err instanceof Error ? err.message : 'create group failed';
		} finally {
			creating = false;
		}
	}

	onMount(() => {
		void load();
	});
</script>

<div class="flex flex-1 flex-col">
	<div class="flex flex-wrap items-center justify-between gap-4 border-b border-[#202938] bg-[#0f131a]/70 px-5 py-2.5">
		<div class="flex flex-wrap items-center gap-3">
			<h1 class="font-sans text-sm font-semibold text-[#eaf0f6]">Groups</h1>
			<span class="rounded-[3px] border border-[#202938] bg-[#141923] px-1.5 py-0 font-mono text-[10px] text-[#8392a5]">
				{groups.length}
			</span>
			<span class="hidden text-[11px] text-[#8392a5] sm:inline">
				{nodes.length} {nodes.length === 1 ? 'workstation' : 'workstations'} / base <span class="font-mono text-[#7ebae4]">{orgChannel}</span>
			</span>
		</div>

		<Button variant={showCreate ? 'outline' : 'default'} size="xs" onclick={() => (showCreate = !showCreate)}>
			{#if showCreate}
				<span>Close</span>
			{:else}
				<PlusIcon size={12} />
				<span>New group</span>
			{/if}
		</Button>
	</div>

	{#if errorMsg}
		<div class="border-b border-[#59262c] bg-[#221114] px-5 py-2 text-xs text-[#df5a5a]">
			{errorMsg}
		</div>
	{/if}

	<div class="flex-1 space-y-4 p-5">
		{#if showCreate}
			<section class="rounded-[4px] border border-[#2a4a73] bg-[#141923] p-4">
				<form class="flex flex-wrap items-end gap-3" onsubmit={handleCreate}>
					<label class="space-y-1">
						<span class="block text-[11px] text-[#8392a5]">Name</span>
						<input
							type="text"
							bind:value={newName}
							placeholder="Engineering Laptops"
							class="h-8 w-64 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
						/>
					</label>
					<label class="space-y-1">
						<span class="block text-[11px] text-[#8392a5]">Channel</span>
						<select
							bind:value={newChannel}
							class="h-8 rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none focus:border-[#7ebae4]"
						>
							<option value="">Inherit ({orgChannel})</option>
							<option value="nixos-26.05">nixos-26.05</option>
							<option value="nixos-unstable">nixos-unstable</option>
						</select>
					</label>
					<Button type="submit" size="default" disabled={creating || !newName.trim()}>
						{creating ? 'Creating...' : 'Create'}
					</Button>
				</form>
			</section>
		{/if}

		{#if groups.length === 0}
			<div class="rounded-[4px] border border-dashed border-[#2c394d] bg-[#0f131a] py-16 text-center text-xs text-[#8392a5]">
				No groups configured
			</div>
		{:else}
			<div class="overflow-x-auto rounded-[4px] border border-[#202938] bg-[#141923]">
				<Table.Root>
					<Table.Header class="border-b border-[#202938] bg-[#0f131a]">
						<Table.Row class="hover:bg-transparent">
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#8392a5]">Group</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Channel</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Workstations</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#8392a5]">Policy</Table.Head>
							<Table.Head class="h-9 px-4 text-right text-[11px] font-medium text-[#8392a5]">Actions</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each groups as g (g.id)}
							{@const groupNodes = nodes.filter((n) => n.group_id === g.id)}
							{@const stats = nodeStats(g.id)}
							{@const onlinePct = stats.total > 0 ? Math.round((stats.online / stats.total) * 100) : 0}
							{@const appCount = (g.policy.apps?.length ?? 0) + (g.policy.flatpaks?.length ?? 0)}
							{@const fw = g.policy.network?.firewall?.enable}
							{@const ssh = g.policy.ssh?.enable}
							<Table.Row class="border-b border-[#202938] last:border-b-0 hover:bg-[#1a212e]">
								<Table.Cell class="px-4 py-3">
									<a href="/groups/{g.id}" class="font-sans text-xs font-medium text-[#eaf0f6] hover:text-[#7ebae4]">
										{g.name}
									</a>
									<div class="mt-0.5 font-mono text-[10px] text-[#556477]">{g.id}</div>
								</Table.Cell>

								<Table.Cell class="py-3">
									{#if g.channel}
										<code class="rounded-[3px] border border-[#2a4a73] bg-[#132338] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]">
											{g.channel}
										</code>
									{:else}
										<code class="rounded-[3px] border border-dashed border-[#2c394d] bg-[#080a0e] px-2 py-0.5 font-mono text-[10px] text-[#8392a5]">
											Inherits {orgChannel}
										</code>
									{/if}
								</Table.Cell>

								<Table.Cell class="py-3">
									<div class="flex flex-wrap items-center gap-3">
										<div class="flex items-center gap-2 font-mono text-[11px]">
											<span class={stats.online > 0 ? 'text-[#38b27a]' : 'text-[#8392a5]'}>
												{stats.online}/{stats.total}
											</span>
											<MeterBar percent={onlinePct} widthClass="w-12" />
										</div>
										{#if groupNodes.length > 0}
											<div class="flex flex-wrap items-center gap-1">
												{#each groupNodes.slice(0, 3) as n (n.id)}
													<a
														href="/nodes/{n.id}"
														class="inline-flex items-center gap-1 rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0.5 font-mono text-[10px] text-[#c2cedb] hover:border-[#2a4a73] hover:text-[#7ebae4]"
													>
														<span class="h-1.5 w-1.5 rounded-full {n.status === 'online' ? 'bg-[#38b27a]' : 'bg-[#4c5b6e]'}"></span>
														<span class="max-w-28 truncate">{n.hostname}</span>
													</a>
												{/each}
												{#if groupNodes.length > 3}
													<span class="font-mono text-[10px] text-[#556477]">+{groupNodes.length - 3}</span>
												{/if}
											</div>
										{/if}
									</div>
								</Table.Cell>

								<Table.Cell class="py-3">
									<div class="flex flex-wrap items-center gap-1.5 text-[11px]">
										<span class="rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0.5 text-[#8392a5]">
											Apps: <span class="font-mono text-[#eaf0f6]">{appCount}</span>
										</span>
										<span class="rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0.5 text-[#8392a5]">
											FW: <span class="font-mono {fw === true ? 'text-[#7ebae4]' : 'text-[#c2cedb]'}">{fw === undefined ? 'Auto' : fw ? 'On' : 'Off'}</span>
										</span>
										<span class="rounded-[3px] border border-[#202938] bg-[#080a0e] px-1.5 py-0.5 text-[#8392a5]">
											SSH: <span class="font-mono {ssh === true ? 'text-[#7ebae4]' : 'text-[#c2cedb]'}">{ssh === undefined ? 'Auto' : ssh ? 'On' : 'Off'}</span>
										</span>
									</div>
								</Table.Cell>

								<Table.Cell class="px-4 py-3 text-right">
									<Button href="/groups/{g.id}" variant="outline" size="xs">
										Open
									</Button>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</div>
		{/if}
	</div>
</div>
