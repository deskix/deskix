<script lang="ts">
	import { goto } from '$app/navigation';
	import CaretDownIcon from 'phosphor-svelte/lib/CaretDownIcon';
	import CaretRightIcon from 'phosphor-svelte/lib/CaretRightIcon';
	import TreeStructureIcon from 'phosphor-svelte/lib/TreeStructureIcon';
	import { shortGen } from '#lib/policy.js';
	import type { GroupView, NodeView, OrgSettingsView } from '#lib/types.js';

	interface Props {
		org: OrgSettingsView | null;
		groups: GroupView[];
		nodes: NodeView[];
		selectedNodeId?: string | null;
		onSelectNode?: (nodeId: string) => void;
	}

	let { org, groups, nodes, selectedNodeId = null, onSelectNode }: Props = $props();

	let collapsed = $state(false);
	let collapsedGroups = $state<Record<string, boolean>>({});
	let hoveredNodeId = $state<string | null>(null);
	let hoveredGroupId = $state<string | null>(null);

	const ORG_X = 24;
	const ORG_W = 224;
	const ORG_H = 52;
	const ORG_BUS_X = 302;
	const GROUP_X = 356;
	const GROUP_W = 248;
	const GROUP_H = 50;
	const NODE_BUS_X = 660;
	const NODE_X = 716;
	const NODE_W = 300;
	const NODE_H = 32;
	const SVG_W = 1040;
	const SLOT_H = 40;
	const PAD_Y = 16;

	const orgChannel = $derived(org?.channel || 'nixos-26.05');
	const orgAppCount = $derived(org?.policy.apps?.length ?? 0);

	interface LayoutNode {
		node: NodeView;
		x: number;
		y: number;
		cy: number;
		isSwitching: boolean;
		activeGen: string;
	}

	interface LayoutGroup {
		id: string;
		name: string;
		channel: string;
		inherited: boolean;
		isCollapsed: boolean;
		x: number;
		y: number;
		cy: number;
		online: number;
		synced: number;
		switching: number;
		offline: number;
		total: number;
		appCount: number;
		children: LayoutNode[];
		summaryY: number;
	}

	const layout = $derived.by(() => {
		const byGroup = new Map<string, NodeView[]>();
		for (const g of groups) {
			byGroup.set(g.id, []);
		}
		for (const n of nodes) {
			const bucket = byGroup.get(n.group_id);
			if (bucket) {
				bucket.push(n);
			} else {
				byGroup.set(n.group_id, [n]);
			}
		}

		const groupMeta = new Map<string, GroupView>();
		for (const g of groups) {
			groupMeta.set(g.id, g);
		}

		let cursorY = PAD_Y;
		const layoutGroups: LayoutGroup[] = [];

		for (const [gId, groupNodes] of byGroup.entries()) {
			const meta = groupMeta.get(gId);
			const isCollapsed = Boolean(collapsedGroups[gId]);
			const visibleSlots = isCollapsed ? 1 : Math.max(1, groupNodes.length);
			const spanStart = cursorY;
			const spanH = Math.max(GROUP_H + 4, visibleSlots * SLOT_H);

			const children: LayoutNode[] = isCollapsed
				? []
				: groupNodes.map((n, idx) => {
						const slotCenterY = spanStart + (spanH / groupNodes.length) * (idx + 0.5);
						const activeGen = n.current_store_path || n.telemetry.active_generation;
						const isSwitching =
							Boolean(n.desired_store_path) && n.desired_store_path !== n.current_store_path;
						return {
							node: n,
							x: NODE_X,
							y: slotCenterY - NODE_H / 2,
							cy: slotCenterY,
							isSwitching,
							activeGen
						};
					});

			let online = 0;
			let synced = 0;
			let switching = 0;
			let offline = 0;
			for (const n of groupNodes) {
				const sw = Boolean(n.desired_store_path) && n.desired_store_path !== n.current_store_path;
				if (n.status === 'online') online += 1;
				else offline += 1;
				if (sw) switching += 1;
				else if (n.status === 'online') synced += 1;
			}

			const groupCy = spanStart + spanH / 2;
			const pinnedChannel = meta?.channel?.trim() || '';
			layoutGroups.push({
				id: gId,
				name: meta?.name || gId,
				channel: pinnedChannel || orgChannel,
				inherited: !pinnedChannel,
				isCollapsed,
				x: GROUP_X,
				y: groupCy - GROUP_H / 2,
				cy: groupCy,
				online,
				synced,
				switching,
				offline,
				total: groupNodes.length,
				appCount: meta?.policy.apps?.length ?? 0,
				children,
				summaryY: groupCy - NODE_H / 2
			});

			cursorY += spanH + 12;
		}

		const svgH = Math.max(120, cursorY + PAD_Y - 12);
		const orgCy = svgH / 2;
		return {
			svgH,
			orgX: ORG_X,
			orgY: orgCy - ORG_H / 2,
			orgCy,
			groups: layoutGroups
		};
	});

	const activeNodeId = $derived(hoveredNodeId ?? selectedNodeId);
	const hasFocus = $derived(activeNodeId !== null || hoveredGroupId !== null);
	const focusedNodeGroupId = $derived.by(() => {
		if (!activeNodeId) return null;
		return nodes.find((n) => n.id === activeNodeId)?.group_id ?? null;
	});

	function isGroupActive(gId: string): boolean {
		if (!hasFocus) return true;
		if (hoveredGroupId === gId) return true;
		if (activeNodeId && focusedNodeGroupId === gId) return true;
		return false;
	}

	function isNodeActive(n: NodeView): boolean {
		if (!hasFocus) return true;
		if (activeNodeId === n.id) return true;
		if (hoveredGroupId === n.group_id) return true;
		return false;
	}

	function isOrgEdgeActive(gId: string): boolean {
		if (!hasFocus) return false;
		return hoveredGroupId === gId || focusedNodeGroupId === gId;
	}

	function isNodeEdgeActive(n: NodeView): boolean {
		if (!hasFocus) return false;
		return activeNodeId === n.id || hoveredGroupId === n.group_id;
	}

	function orthoPath(x1: number, y1: number, busX: number, x2: number, y2: number): string {
		if (Math.abs(y1 - y2) < 0.5) {
			return `M ${x1} ${y1} H ${x2}`;
		}
		return `M ${x1} ${y1} H ${busX} V ${y2} H ${x2}`;
	}

	function truncate(text: string, maxLen: number): string {
		return text.length > maxLen ? `${text.slice(0, maxLen - 1)}...` : text;
	}

	function toggleGroupBranch(e: MouseEvent | KeyboardEvent, gId: string) {
		e.stopPropagation();
		if ('key' in e && e.key !== 'Enter' && e.key !== ' ') return;
		if ('key' in e) e.preventDefault();
		collapsedGroups = {
			...collapsedGroups,
			[gId]: !collapsedGroups[gId]
		};
	}

	function handleNodeClick(nId: string) {
		if (onSelectNode) {
			onSelectNode(nId);
		} else {
			void goto(`/nodes/${nId}`);
		}
	}

	function navigateOnKey(e: KeyboardEvent, fn: () => void) {
		if (e.key === 'Enter' || e.key === ' ') {
			e.preventDefault();
			fn();
		}
	}
</script>

<section
	class="instrument-frame rounded-[3px] border border-[#22262d] bg-[#15181c] {hasFocus
		? 'instrument-active'
		: ''}"
>
	<div class="flex flex-wrap items-center justify-between gap-3 border-b border-[#22262d] bg-[#101215] px-4 py-2">
		<div class="flex items-center gap-2">
			<TreeStructureIcon size={14} class="text-[#7ebae4]" />
			<h2 class="text-xs font-semibold text-[#edf1f5]">Fleet topology</h2>
		</div>

		<div class="flex flex-wrap items-center gap-4 text-[11px] text-[#7d8794]">
			<div class="hidden items-center gap-3.5 sm:flex">
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-[1px] border border-[#4f80d8] bg-[#101b29]"></span>
					<span>Org</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-[1px] border border-[#7ebae4] bg-[#15181c]"></span>
					<span>Group</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-1.5 w-1.5 rounded-full bg-[#34b87a]"></span>
					<span>Synced</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-1.5 w-1.5 rounded-full bg-[#e0a038]"></span>
					<span>Switching</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-1.5 w-1.5 rounded-full bg-[#4d5663]"></span>
					<span>Offline</span>
				</span>
			</div>

			<button
				type="button"
				class="inline-flex cursor-pointer items-center gap-1 rounded-[2px] px-2 py-0.5 text-[11px] font-medium text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]"
				onclick={() => (collapsed = !collapsed)}
			>
				{#if collapsed}
					<CaretRightIcon size={12} />
					<span>Expand</span>
				{:else}
					<CaretDownIcon size={12} />
					<span>Collapse</span>
				{/if}
			</button>
		</div>
	</div>

	{#if !collapsed}
		<div class="overflow-x-auto bg-[#060708] p-2">
			{#if layout.groups.length === 0}
				<div class="py-10 text-center text-xs text-[#7d8794]">
					No groups or nodes configured yet.
				</div>
			{:else}
				<svg
					viewBox="0 0 {SVG_W} {layout.svgH}"
					class="block h-auto w-full min-w-[760px]"
					aria-label="Declarative Nix topology map"
				>
					<!-- Pass 1: inactive orthogonal bus paths -->
					{#each layout.groups as grp (grp.id)}
						{@const active = isOrgEdgeActive(grp.id)}
						{#if !active}
							<path
								d={orthoPath(layout.orgX + ORG_W, layout.orgCy, ORG_BUS_X, grp.x, grp.cy)}
								fill="none"
								stroke="#2c394d"
								stroke-width="1.25"
								stroke-dasharray={grp.inherited ? '4 3' : undefined}
								opacity={hasFocus ? 0.35 : 1}
							/>
						{/if}
					{/each}

					{#each layout.groups as grp (grp.id)}
						{#if grp.isCollapsed || grp.children.length === 0}
							{@const active = isOrgEdgeActive(grp.id)}
							{#if !active}
								<path
									d={orthoPath(grp.x + GROUP_W, grp.cy, NODE_BUS_X, NODE_X, grp.summaryY + NODE_H / 2)}
									fill="none"
									stroke="#2c394d"
									stroke-width="1.25"
									stroke-dasharray={grp.children.length === 0 ? '3 3' : undefined}
									opacity={hasFocus ? 0.35 : 0.9}
								/>
							{/if}
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const active = isNodeEdgeActive(item.node)}
								{#if !active && !item.isSwitching}
									<path
										d={orthoPath(grp.x + GROUP_W, grp.cy, NODE_BUS_X, item.x, item.cy)}
										fill="none"
										stroke="#2c394d"
										stroke-width="1.25"
										opacity={hasFocus ? 0.35 : 1}
									/>
								{/if}
							{/each}
						{/if}
					{/each}

					<!-- Pass 2: active and switching orthogonal bus paths on top -->
					{#each layout.groups as grp (grp.id)}
						{@const active = isOrgEdgeActive(grp.id)}
						{#if active}
							<path
								d={orthoPath(layout.orgX + ORG_W, layout.orgCy, ORG_BUS_X, grp.x, grp.cy)}
								fill="none"
								stroke="#7ebae4"
								stroke-width="1.75"
							/>
						{/if}
					{/each}

					{#each layout.groups as grp (grp.id)}
						{#if grp.isCollapsed || grp.children.length === 0}
							{@const active = isOrgEdgeActive(grp.id)}
							{#if active}
								<path
									d={orthoPath(grp.x + GROUP_W, grp.cy, NODE_BUS_X, NODE_X, grp.summaryY + NODE_H / 2)}
									fill="none"
									stroke="#7ebae4"
									stroke-width="1.75"
									stroke-dasharray={grp.children.length === 0 ? '3 3' : undefined}
								/>
							{/if}
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const active = isNodeEdgeActive(item.node)}
								{#if active || item.isSwitching}
									<path
										d={orthoPath(grp.x + GROUP_W, grp.cy, NODE_BUS_X, item.x, item.cy)}
										fill="none"
										stroke={item.isSwitching && !active ? '#e0a038' : '#7ebae4'}
										stroke-width={active ? 1.75 : 1.5}
										stroke-dasharray={item.isSwitching ? '5 3' : undefined}
										opacity={hasFocus && !active ? 0.45 : 1}
									/>
								{/if}
							{/each}
						{/if}
					{/each}

					<!-- Square 4x4 terminal pads at bus junctions -->
					<rect
						x={layout.orgX + ORG_W - 2}
						y={layout.orgCy - 2}
						width="4"
						height="4"
						fill={hasFocus ? '#7ebae4' : '#4f80d8'}
					/>
					<rect
						x={ORG_BUS_X - 2}
						y={layout.orgCy - 2}
						width="4"
						height="4"
						fill={hasFocus ? '#7ebae4' : '#2c394d'}
					/>

					{#each layout.groups as grp (grp.id)}
						{@const orgEdgeOn = isOrgEdgeActive(grp.id)}
						{@const grpAnyNodeOn =
							orgEdgeOn ||
							grp.children.some((c) => isNodeEdgeActive(c.node) || c.isSwitching)}
						<rect
							x={grp.x - 2}
							y={grp.cy - 2}
							width="4"
							height="4"
							fill={orgEdgeOn ? '#7ebae4' : '#2c394d'}
						/>
						<rect
							x={grp.x + GROUP_W - 2}
							y={grp.cy - 2}
							width="4"
							height="4"
							fill={grpAnyNodeOn && (orgEdgeOn || grp.children.some((c) => isNodeEdgeActive(c.node)))
								? '#7ebae4'
								: grp.children.some((c) => c.isSwitching)
									? '#e0a038'
									: '#2c394d'}
						/>
						<rect
							x={NODE_BUS_X - 2}
							y={grp.cy - 2}
							width="4"
							height="4"
							fill={orgEdgeOn || grp.children.some((c) => isNodeEdgeActive(c.node))
								? '#7ebae4'
								: '#2c394d'}
						/>
						{#if grp.isCollapsed || grp.children.length === 0}
							<rect
								x={NODE_X - 2}
								y={grp.summaryY + NODE_H / 2 - 2}
								width="4"
								height="4"
								fill={orgEdgeOn ? '#7ebae4' : '#2c394d'}
							/>
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const active = isNodeEdgeActive(item.node)}
								<rect
									x={item.x - 2}
									y={item.cy - 2}
									width="4"
									height="4"
									fill={active ? '#7ebae4' : item.isSwitching ? '#e0a038' : '#2c394d'}
								/>
							{/each}
						{/if}
					{/each}

					<!-- Org anchor -->
					<g
						transform="translate({layout.orgX}, {layout.orgY})"
						role="button"
						tabindex="0"
						aria-label="Open Organization settings"
						class="cursor-pointer outline-none"
						onclick={() => void goto('/org')}
						onkeydown={(e) => navigateOnKey(e, () => void goto('/org'))}
					>
						<rect
							width={ORG_W}
							height={ORG_H}
							rx="2"
							fill={hasFocus ? '#101b29' : '#15181c'}
							stroke={hasFocus ? '#7ebae4' : '#4f80d8'}
							stroke-width="1.25"
						/>
						<rect width="2" height={ORG_H} x="0" y="0" fill={hasFocus ? '#7ebae4' : '#4f80d8'} />
						<text x="12" y="19" fill="#edf1f5" font-size="12" font-weight="600">
							{truncate(org?.name || 'Organization', 22)}
						</text>
						<text x="12" y="37" fill="#7d8794" font-size="10" class="font-mono">
							{truncate(orgChannel, 16)} / {orgAppCount} pkgs
						</text>
						<text x={ORG_W - 10} y="19" text-anchor="end" fill="#7ebae4" font-size="9" class="font-mono">
							ORG
						</text>
					</g>

					<!-- Group nodes -->
					{#each layout.groups as grp (grp.id)}
						{@const focused = isGroupActive(grp.id)}
						{@const barW = GROUP_W - 24}
						{@const syncedW = grp.total > 0 ? (barW * grp.synced) / grp.total : 0}
						{@const switchW = grp.total > 0 ? (barW * grp.switching) / grp.total : 0}
						{@const offlineW = grp.total > 0 ? (barW * grp.offline) / grp.total : 0}
						{@const edgeOn = isOrgEdgeActive(grp.id)}
						<g
							transform="translate({grp.x}, {grp.y})"
							role="button"
							tabindex="0"
							aria-label="Open group {grp.name}"
							class="cursor-pointer outline-none"
							opacity={focused ? 1 : 0.4}
							onmouseenter={() => (hoveredGroupId = grp.id)}
							onmouseleave={() => (hoveredGroupId = null)}
							onclick={() => void goto(`/groups/${grp.id}`)}
							onkeydown={(e) => navigateOnKey(e, () => void goto(`/groups/${grp.id}`))}
						>
							<rect
								width={GROUP_W}
								height={GROUP_H}
								rx="2"
								fill={edgeOn ? '#101b29' : '#15181c'}
								stroke={edgeOn
									? '#7ebae4'
									: grp.inherited
										? '#323944'
										: '#4f80d8'}
								stroke-width="1.25"
							/>
							<text x="12" y="18" fill="#edf1f5" font-size="11.5" font-weight="600">
								{truncate(grp.name, 20)}
							</text>
							<text
								x={GROUP_W - 34}
								y="18"
								text-anchor="end"
								fill={grp.online > 0 ? '#34b87a' : '#7d8794'}
								font-size="10"
								class="font-mono"
							>
								{grp.online}/{grp.total}
							</text>

							<!-- Branch collapse toggle -->
							{#if grp.total > 0}
								<g
									transform="translate({GROUP_W - 25}, 7)"
									role="button"
									tabindex="0"
									aria-label="{grp.isCollapsed ? 'Expand' : 'Collapse'} {grp.name} branch"
									class="cursor-pointer outline-none"
									onclick={(e) => toggleGroupBranch(e, grp.id)}
									onkeydown={(e) => toggleGroupBranch(e, grp.id)}
								>
									<rect width="15" height="15" rx="2" fill="#060708" stroke="#323944" stroke-width="1" />
									<text
										x="7.5"
										y="8"
										text-anchor="middle"
										dominant-baseline="central"
										fill="#bcc4ce"
										font-size="10"
										class="font-mono"
									>
										{grp.isCollapsed ? '+' : '-'}
									</text>
								</g>
							{/if}

							<text x="12" y="33" fill="#7d8794" font-size="9.5" class="font-mono">
								{grp.inherited ? `inherit (${truncate(grp.channel, 12)})` : truncate(grp.channel, 18)}
							</text>
							<text x={GROUP_W - 12} y="33" text-anchor="end" fill="#515a66" font-size="9.5" class="font-mono">
								{grp.appCount} pkgs
							</text>

							<!-- Segmented aggregate health bar -->
							<rect x="12" y="41" width={barW} height="2" fill="#1b1f25" />
							{#if grp.total > 0}
								{#if syncedW > 0}
									<rect x="12" y="41" width={syncedW} height="2" fill="#34b87a" />
								{/if}
								{#if switchW > 0}
									<rect x={12 + syncedW} y="41" width={switchW} height="2" fill="#e0a038" />
								{/if}
								{#if offlineW > 0}
									<rect x={12 + syncedW + switchW} y="41" width={offlineW} height="2" fill="#4d5663" />
								{/if}
							{/if}
						</g>

						{#if grp.isCollapsed && grp.total > 0}
							<g
								transform="translate({NODE_X}, {grp.summaryY})"
								role="button"
								tabindex="0"
								aria-label="Expand {grp.name} workstations"
								class="cursor-pointer outline-none"
								opacity={focused ? 1 : 0.4}
								onclick={(e) => toggleGroupBranch(e, grp.id)}
								onkeydown={(e) => toggleGroupBranch(e, grp.id)}
							>
								<rect
									width={NODE_W}
									height={NODE_H}
									rx="2"
									fill="#15181c"
									stroke="#323944"
									stroke-width="1"
									stroke-dasharray="4 3"
								/>
								<text
									x="12"
									y={NODE_H / 2}
									dominant-baseline="central"
									fill="#bcc4ce"
									font-size="10.5"
									class="font-mono"
								>
									{grp.total} {grp.total === 1 ? 'node' : 'nodes'} ({grp.online} online)
								</text>
								<text
									x={NODE_W - 12}
									y={NODE_H / 2}
									text-anchor="end"
									dominant-baseline="central"
									fill="#7ebae4"
									font-size="9.5"
									class="font-mono"
								>
									expand
								</text>
							</g>
						{:else if grp.children.length === 0}
							<g transform="translate({NODE_X}, {grp.summaryY})" opacity={focused ? 0.9 : 0.35}>
								<rect
									width={NODE_W}
									height={NODE_H}
									rx="2"
									fill="#101215"
									stroke="#22262d"
									stroke-width="1"
									stroke-dasharray="4 3"
								/>
								<text
									x={NODE_W / 2}
									y={NODE_H / 2}
									text-anchor="middle"
									dominant-baseline="central"
									fill="#515a66"
									font-size="10"
									class="font-mono"
								>
									no nodes assigned
								</text>
							</g>
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const n = item.node}
								{@const nFocused = isNodeActive(n)}
								{@const isOnline = n.status === 'online'}
								{@const isSelected = selectedNodeId === n.id}
								{@const isHighlighted = isSelected || hoveredNodeId === n.id}
								{@const stroke = isHighlighted
									? '#7ebae4'
									: item.isSwitching
										? '#4d3a1a'
										: isOnline
											? '#1c4532'
											: '#22262d'}
								<g
									transform="translate({item.x}, {item.y})"
									role="button"
									tabindex="0"
									aria-label="Inspect node {n.hostname}"
									class="cursor-pointer outline-none"
									opacity={nFocused ? 1 : 0.4}
									onmouseenter={() => (hoveredNodeId = n.id)}
									onmouseleave={() => (hoveredNodeId = null)}
									onclick={() => handleNodeClick(n.id)}
									onkeydown={(e) => navigateOnKey(e, () => handleNodeClick(n.id))}
								>
									<rect
										width={NODE_W}
										height={NODE_H}
										rx="2"
										fill={isHighlighted ? '#101b29' : '#15181c'}
										stroke={stroke}
										stroke-width={isHighlighted ? 1.5 : 1}
									/>
									<circle
										cx="14"
										cy={NODE_H / 2}
										r="3"
										fill={item.isSwitching ? '#e0a038' : isOnline ? '#34b87a' : '#4d5663'}
									/>
									<text
										x="24"
										y={NODE_H / 2}
										dominant-baseline="central"
										fill="#edf1f5"
										font-size="11"
										font-weight="600"
										class="font-mono"
									>
										{truncate(n.hostname, 16)}
									</text>
									<text
										x={NODE_W - 64}
										y={NODE_H / 2}
										text-anchor="end"
										dominant-baseline="central"
										fill={item.isSwitching ? '#e0a038' : '#7ebae4'}
										font-size="9.5"
										class="font-mono"
									>
										{truncate(shortGen(item.activeGen), 12)}
									</text>
									<text
										x={NODE_W - 10}
										y={NODE_H / 2}
										text-anchor="end"
										dominant-baseline="central"
										fill={item.isSwitching ? '#e0a038' : isOnline ? '#34b87a' : '#515a66'}
										font-size="9.5"
										class="font-mono"
									>
										{item.isSwitching ? 'switch' : isOnline ? 'online' : 'offline'}
									</text>
								</g>
							{/each}
						{/if}
					{/each}
				</svg>
			{/if}
		</div>
	{/if}
</section>
