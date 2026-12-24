<script lang="ts">
	import { onMount } from 'svelte';
	import { createGroup, getOrg, listGroups, listNodes } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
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

<div class="space-y-6">
	<div class="flex items-center justify-between">
		<h1 class="text-lg font-semibold tracking-tight">Groups</h1>
		<Button variant="outline" size="sm" onclick={() => (showCreate = !showCreate)}>
			{showCreate ? 'Close' : '+ New Group'}
		</Button>
	</div>

	{#if errorMsg}
		<div class="border border-destructive/50 px-4 py-3 text-xs text-destructive">
			{errorMsg}
		</div>
	{/if}

	{#if showCreate}
		<Card.Root class="shadow-none">
			<Card.Header class="border-b pb-3">
				<Card.Title class="text-sm">New Group</Card.Title>
			</Card.Header>
			<Card.Content class="pt-4">
				<form class="flex flex-wrap items-end gap-3" onsubmit={handleCreate}>
					<label class="space-y-1">
						<span class="block text-[11px] uppercase tracking-wider text-muted-foreground">
							Name
						</span>
						<input
							type="text"
							bind:value={newName}
							placeholder="Engineering Laptops"
							class="h-8 w-64 border bg-black px-2.5 text-xs outline-none focus:border-ring"
						/>
					</label>
					<label class="space-y-1">
						<span class="block text-[11px] uppercase tracking-wider text-muted-foreground">
							Channel
						</span>
						<select
							bind:value={newChannel}
							class="h-8 border bg-black px-2.5 text-xs outline-none focus:border-ring"
						>
							<option value="">Inherit ({orgChannel})</option>
							<option value="nixos-26.05">nixos-26.05</option>
							<option value="nixos-unstable">nixos-unstable</option>
						</select>
					</label>
					<Button type="submit" size="sm" disabled={creating || !newName.trim()}>
						{creating ? 'Creating…' : 'Create'}
					</Button>
				</form>
			</Card.Content>
		</Card.Root>
	{/if}

	<Card.Root class="shadow-none">
		<Card.Content class="p-0">
			{#if groups.length === 0}
				<div class="py-10 text-center text-xs text-muted-foreground">
					No groups.
				</div>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>Group</Table.Head>
							<Table.Head>Channel</Table.Head>
							<Table.Head>Nodes</Table.Head>
							<Table.Head>Apps</Table.Head>
							<Table.Head>Firewall / SSH</Table.Head>
							<Table.Head class="text-right"></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each groups as g (g.id)}
							{@const stats = nodeStats(g.id)}
							{@const appCount = (g.policy.apps?.length ?? 0) + (g.policy.flatpaks?.length ?? 0)}
							{@const fw = g.policy.network?.firewall?.enable}
							{@const ssh = g.policy.ssh?.enable}
							<Table.Row>
								<Table.Cell>
									<a href="/groups/{g.id}" class="font-medium hover:underline">{g.name}</a>
									<div class="font-mono text-[11px] text-muted-foreground">{g.id}</div>
								</Table.Cell>
								<Table.Cell>
									{#if g.channel}
										<code class="border bg-black px-2 py-0.5 font-mono text-xs">
											{g.channel}
										</code>
									{:else}
										<code class="border bg-black px-2 py-0.5 font-mono text-xs text-muted-foreground">
											inherit ({orgChannel})
										</code>
									{/if}
								</Table.Cell>
								<Table.Cell class="font-mono text-xs">
									<span class={stats.online > 0 ? 'text-emerald-500' : 'text-muted-foreground'}>
										{stats.online}
									</span>
									/ {stats.total}
								</Table.Cell>
								<Table.Cell class="font-mono text-xs">{appCount}</Table.Cell>
								<Table.Cell class="font-mono text-xs text-muted-foreground">
									fw:{fw === undefined ? 'auto' : fw ? 'on' : 'off'} / ssh:{ssh === undefined
										? 'auto'
										: ssh
											? 'on'
											: 'off'}
								</Table.Cell>
								<Table.Cell class="text-right">
									<Button href="/groups/{g.id}" variant="outline" size="xs">
										Configure
									</Button>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>
</div>
