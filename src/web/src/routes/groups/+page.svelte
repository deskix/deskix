<script lang="ts">
	import { onMount } from 'svelte';
	import { createGroup, getOrg, listGroups, listNodes } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import MeterBar from '#lib/components/MeterBar.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { headerState } from '#lib/header.svelte.js';
	import PlusIcon from 'phosphor-svelte/lib/PlusIcon';
	import type { GroupView, NodeView } from '#lib/types.js';

	const headerOwner = Symbol('groups-header');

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

	$effect(() => {
		headerState.set(headerOwner, {
			crumbs: [{ label: 'Groups', href: '/groups' }],
			badge: String(groups.length),
			metrics: groupsMetrics,
			actions: groupsActions
		});
	});

	onMount(() => {
		void load();
		return () => headerState.clear(headerOwner);
	});
</script>

{#snippet groupsMetrics()}
	<span class="text-[11px] whitespace-nowrap text-[#7d8794]">
		{nodes.length} {nodes.length === 1 ? 'workstation' : 'workstations'} / base <span class="font-mono text-[#7ebae4]">{orgChannel}</span>
	</span>
{/snippet}

{#snippet groupsActions()}
	<Button variant={showCreate ? 'outline' : 'default'} size="xs" onclick={() => (showCreate = !showCreate)}>
		{#if showCreate}
			<span>Close</span>
		{:else}
			<PlusIcon size={12} />
			<span>New group</span>
		{/if}
	</Button>
{/snippet}

<div class="flex min-w-0 flex-1 flex-col">
	{#if errorMsg}
		<div class="border-b border-[#522328] bg-[#1f1012] px-5 py-2 text-xs text-[#e05858]">
			{errorMsg}
		</div>
	{/if}

	<div class="flex-1 space-y-4 p-5">
		{#if showCreate}
			<section class="rounded-[3px] border border-[#26466d] bg-[#15181c] p-4">
				<form class="flex flex-wrap items-end gap-3" onsubmit={handleCreate}>
					<label class="space-y-1">
						<span class="block text-[11px] text-[#7d8794]">Name</span>
						<input
							type="text"
							bind:value={newName}
							placeholder="Engineering Laptops"
							class="h-8 w-64 rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
						/>
					</label>
					<label class="space-y-1">
						<span class="block text-[11px] text-[#7d8794]">Channel</span>
						<select
							bind:value={newChannel}
							class="h-8 rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 font-mono text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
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
			<div class="rounded-[3px] border border-dashed border-[#323944] bg-[#101215] py-16 text-center text-xs text-[#7d8794]">
				No groups configured
			</div>
		{:else}
			<div class="overflow-x-auto rounded-[3px] border border-[#22262d] bg-[#15181c]">
				<Table.Root>
					<Table.Header class="border-b border-[#22262d] bg-[#101215]">
						<Table.Row class="hover:bg-transparent">
							<Table.Head class="h-9 px-4 text-[11px] font-medium text-[#7d8794]">Group</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Channel</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Workstations</Table.Head>
							<Table.Head class="h-9 text-[11px] font-medium text-[#7d8794]">Policy</Table.Head>
							<Table.Head class="h-9 px-4 text-right text-[11px] font-medium text-[#7d8794]">Actions</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each groups as g (g.id)}
							{@const groupNodes = nodes.filter((n) => n.group_id === g.id)}
							{@const stats = nodeStats(g.id)}
							{@const onlinePct = stats.total > 0 ? Math.round((stats.online / stats.total) * 100) : 0}
							{@const appCount = g.policy.apps?.length ?? 0}
							{@const fw = g.policy.network?.firewall?.enable}
							{@const ssh = g.policy.ssh?.enable}
							<Table.Row class="border-b border-[#22262d] last:border-b-0 hover:bg-[#1b1f25]">
								<Table.Cell class="px-4 py-3">
									<a href="/groups/{g.id}" class="font-sans text-xs font-medium text-[#edf1f5] hover:text-[#7ebae4]">
										{g.name}
									</a>
									<div class="mt-0.5 font-mono text-[10px] text-[#515a66]">{g.id}</div>
								</Table.Cell>

								<Table.Cell class="py-3">
									{#if g.channel}
										<code class="rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 font-mono text-[10px] text-[#7ebae4]">
											{g.channel}
										</code>
									{:else}
										<code class="rounded-[2px] border border-dashed border-[#323944] bg-[#060708] px-2 py-0.5 font-mono text-[10px] text-[#7d8794]">
											Inherits {orgChannel}
										</code>
									{/if}
								</Table.Cell>

								<Table.Cell class="py-3">
									<div class="flex flex-wrap items-center gap-3">
										<div class="flex items-center gap-2 font-mono text-[11px]">
											<span class={stats.online > 0 ? 'text-[#34b87a]' : 'text-[#7d8794]'}>
												{stats.online}/{stats.total}
											</span>
											<MeterBar percent={onlinePct} widthClass="w-12" />
										</div>
										{#if groupNodes.length > 0}
											<div class="flex flex-wrap items-center gap-1.5 font-mono text-[10px]">
												{#each groupNodes.slice(0, 3) as n (n.id)}
													<a
														href="/nodes/{n.id}"
														class="inline-flex items-center gap-1 text-[#bcc4ce] hover:text-[#7ebae4]"
													>
														<span class="h-1.5 w-1.5 rounded-full {n.status === 'online' ? 'bg-[#34b87a]' : 'bg-[#4d5663]'}"></span>
														<span class="max-w-28 truncate">{n.hostname}</span>
													</a>
												{/each}
												{#if groupNodes.length > 3}
													<span class="text-[#515a66]">+{groupNodes.length - 3}</span>
												{/if}
											</div>
										{/if}
									</div>
								</Table.Cell>

								<Table.Cell class="py-3">
									<div class="flex flex-wrap items-center gap-3 font-mono text-[11px] text-[#7d8794]">
										<span>Pkgs <span class="text-[#edf1f5]">{appCount}</span></span>
										<span>FW <span class={fw === true ? 'text-[#7ebae4]' : 'text-[#bcc4ce]'}>{fw === undefined ? 'Auto' : fw ? 'On' : 'Off'}</span></span>
										<span>SSH <span class={ssh === true ? 'text-[#7ebae4]' : 'text-[#bcc4ce]'}>{ssh === undefined ? 'Auto' : ssh ? 'On' : 'Off'}</span></span>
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
