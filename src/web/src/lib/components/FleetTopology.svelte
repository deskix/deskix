<script lang="ts">
	import { goto } from '$app/navigation';
	import CaretDownIcon from 'phosphor-svelte/lib/CaretDownIcon';
	import CaretRightIcon from 'phosphor-svelte/lib/CaretRightIcon';
	import TreeStructureIcon from 'phosphor-svelte/lib/TreeStructureIcon';
	import { pct, shortGen } from '#lib/policy.js';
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
	const ORG_H = 66;
	const GROUP_X = 360;
	const GROUP_W = 250;
	const GROUP_H = 64;
	const NODE_X = 720;
	const NODE_W = 296;
	const NODE_H = 48;
	const SVG_W = 1040;
	const SLOT_H = 60;
	const PAD_Y = 20;

	const orgChannel = $derived(org?.channel || 'nixos-26.05');
	const orgAppCount = $derived((org?.policy.apps?.length ?? 0) + (org?.policy.flatpaks?.length ?? 0));

	interface LayoutNode {
		node: NodeView;
		x: number;
		y: number;
		cy: number;
		isSwitching: boolean;
		cpuPct: number;
		ramPct: number;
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
			const spanH = Math.max(GROUP_H + 6, visibleSlots * SLOT_H);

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
							cpuPct: Math.min(100, Math.round(n.telemetry.cpu_percent)),
							ramPct: pct(n.telemetry.ram_used_mb, n.telemetry.ram_total_mb),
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
				appCount: (meta?.policy.apps?.length ?? 0) + (meta?.policy.flatpaks?.length ?? 0),
				children,
				summaryY: groupCy - NODE_H / 2
			});

			cursorY += spanH + 14;
		}

		const svgH = Math.max(164, cursorY + PAD_Y - 14);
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

	function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
		const midX = (x1 + x2) / 2;
		return `M ${x1} ${y1} C ${midX} ${y1}, ${midX} ${y2}, ${x2} ${y2}`;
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

<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
	<div class="flex flex-wrap items-center justify-between gap-3 border-b border-[#202938] bg-[#0f131a] px-4 py-2">
		<div class="flex items-center gap-2">
			<TreeStructureIcon size={14} class="text-[#7ebae4]" />
			<h2 class="text-xs font-semibold text-[#eaf0f6]">Fleet topology</h2>
		</div>

		<div class="flex flex-wrap items-center gap-4 text-[11px] text-[#8392a5]">
			<div class="hidden items-center gap-3.5 sm:flex">
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-[1px] border border-[#5277c3] bg-[#132338]"></span>
					<span>Org</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-[1px] border border-[#7ebae4] bg-[#141923]"></span>
					<span>Group</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-full bg-[#38b27a]"></span>
					<span>Synced</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-full bg-[#d99b38]"></span>
					<span>Switching</span>
				</span>
				<span class="inline-flex items-center gap-1.5">
					<span class="h-2 w-2 rounded-full bg-[#4c5b6e]"></span>
					<span>Offline</span>
				</span>
			</div>

			<button
				type="button"
				class="inline-flex cursor-pointer items-center gap-1 rounded-[3px] px-2 py-0.5 text-[11px] font-medium text-[#8392a5] hover:bg-[#1a212e] hover:text-[#eaf0f6]"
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
		<div class="overflow-x-auto bg-[#080a0e] p-2">
			{#if layout.groups.length === 0}
				<div class="py-10 text-center text-xs text-[#8392a5]">
					No groups or nodes configured yet.
				</div>
			{:else}
				<svg
					viewBox="0 0 {SVG_W} {layout.svgH}"
					class="block h-auto w-full min-w-[760px]"
					aria-label="Declarative Nix topology map"
				>
					<!-- Edges: Org -> Group -->
					{#each layout.groups as grp (grp.id)}
						{@const active = isOrgEdgeActive(grp.id)}
						{@const dimmed = hasFocus && !active}
						<path
							d={bezierPath(layout.orgX + ORG_W, layout.orgCy, grp.x, grp.cy)}
							fill="none"
							stroke={active ? '#7ebae4' : grp.inherited ? '#2c394d' : '#5277c3'}
							stroke-width={active ? 2 : 1.5}
							stroke-dasharray={grp.inherited ? '4 4' : undefined}
							opacity={dimmed ? 0.25 : 1}
						/>
					{/each}

					<!-- Edges: Group -> Node / Summary -->
					{#each layout.groups as grp (grp.id)}
						{#if grp.isCollapsed || grp.children.length === 0}
							{@const active = isOrgEdgeActive(grp.id)}
							{@const dimmed = hasFocus && !active}
							<path
								d={bezierPath(grp.x + GROUP_W, grp.cy, NODE_X, grp.summaryY + NODE_H / 2)}
								fill="none"
								stroke={active ? '#7ebae4' : '#2c394d'}
								stroke-width="1.25"
								stroke-dasharray={grp.children.length === 0 ? '3 4' : undefined}
								opacity={dimmed ? 0.25 : 0.85}
							/>
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const active = isNodeEdgeActive(item.node)}
								{@const dimmed = hasFocus && !active}
								{@const isOnline = item.node.status === 'online'}
								<path
									d={bezierPath(grp.x + GROUP_W, grp.cy, item.x, item.cy)}
									fill="none"
									stroke={item.isSwitching
										? '#d99b38'
										: active
											? '#7ebae4'
											: isOnline
												? '#3a6282'
												: '#2c394d'}
									stroke-width={active ? 2 : 1.5}
									stroke-dasharray={item.isSwitching ? '5 3' : undefined}
									opacity={dimmed ? 0.25 : 1}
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
							rx="4"
							fill="#141923"
							stroke="#5277c3"
							stroke-width="1.5"
						/>
						<rect width="3" height={ORG_H} x="0" y="0" rx="1" fill="#5277c3" />
						<text x="14" y="21" fill="#7ebae4" font-size="9.5" font-weight="600" class="font-mono">
							ORG
						</text>
						<text x="14" y="38" fill="#eaf0f6" font-size="13" font-weight="600">
							{truncate(org?.name || 'Organization', 22)}
						</text>
						<text x="14" y="54" fill="#8392a5" font-size="10" class="font-mono">
							{truncate(orgChannel, 16)} / {orgAppCount} apps
						</text>
					</g>

					<!-- Group nodes -->
					{#each layout.groups as grp (grp.id)}
						{@const focused = isGroupActive(grp.id)}
						{@const barW = GROUP_W - 28}
						{@const syncedW = grp.total > 0 ? (barW * grp.synced) / grp.total : 0}
						{@const switchW = grp.total > 0 ? (barW * grp.switching) / grp.total : 0}
						{@const offlineW = grp.total > 0 ? (barW * grp.offline) / grp.total : 0}
						<g
							transform="translate({grp.x}, {grp.y})"
							role="button"
							tabindex="0"
							aria-label="Open group {grp.name}"
							class="cursor-pointer outline-none"
							opacity={focused ? 1 : 0.35}
							onmouseenter={() => (hoveredGroupId = grp.id)}
							onmouseleave={() => (hoveredGroupId = null)}
							onclick={() => void goto(`/groups/${grp.id}`)}
							onkeydown={(e) => navigateOnKey(e, () => void goto(`/groups/${grp.id}`))}
						>
							<rect
								width={GROUP_W}
								height={GROUP_H}
								rx="4"
								fill="#141923"
								stroke={hoveredGroupId === grp.id
									? '#7ebae4'
									: grp.inherited
										? '#2c394d'
										: '#7ebae4'}
								stroke-width="1.25"
							/>
							<text x="14" y="22" fill="#eaf0f6" font-size="12" font-weight="600">
								{truncate(grp.name, 20)}
							</text>
							<text
								x={GROUP_W - 36}
								y="22"
								text-anchor="end"
								fill={grp.online > 0 ? '#38b27a' : '#8392a5'}
								font-size="10"
								class="font-mono"
							>
								{grp.online}/{grp.total}
							</text>

							<!-- Branch collapse toggle -->
							{#if grp.total > 0}
								<g
									transform="translate({GROUP_W - 26}, 10)"
									role="button"
									tabindex="0"
									aria-label="{grp.isCollapsed ? 'Expand' : 'Collapse'} {grp.name} branch"
									class="cursor-pointer outline-none"
									onclick={(e) => toggleGroupBranch(e, grp.id)}
									onkeydown={(e) => toggleGroupBranch(e, grp.id)}
								>
									<rect width="16" height="16" rx="2" fill="#0f131a" stroke="#2c394d" stroke-width="1" />
									<text
										x="8"
										y="8.5"
										text-anchor="middle"
										dominant-baseline="central"
										fill="#c2cedb"
										font-size="11"
										class="font-mono"
									>
										{grp.isCollapsed ? '+' : '-'}
									</text>
								</g>
							{/if}

							<text x="14" y="39" fill="#8392a5" font-size="10" class="font-mono">
								{grp.inherited ? `inherit (${truncate(grp.channel, 12)})` : truncate(grp.channel, 18)}
							</text>
							<text x={GROUP_W - 14} y="39" text-anchor="end" fill="#556477" font-size="9.5" class="font-mono">
								{grp.appCount} apps
							</text>

							<!-- Segmented aggregate health bar -->
							<rect x="14" y="49" width={barW} height="3" rx="1" fill="#1d2633" />
							{#if grp.total > 0}
								{#if syncedW > 0}
									<rect x="14" y="49" width={syncedW} height="3" rx="0.5" fill="#38b27a" />
								{/if}
								{#if switchW > 0}
									<rect x={14 + syncedW} y="49" width={switchW} height="3" rx="0.5" fill="#d99b38" />
								{/if}
								{#if offlineW > 0}
									<rect x={14 + syncedW + switchW} y="49" width={offlineW} height="3" rx="0.5" fill="#4c5b6e" />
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
								opacity={focused ? 1 : 0.35}
								onclick={(e) => toggleGroupBranch(e, grp.id)}
								onkeydown={(e) => toggleGroupBranch(e, grp.id)}
							>
								<rect
									width={NODE_W}
									height={NODE_H}
									rx="4"
									fill="#141923"
									stroke="#2c394d"
									stroke-width="1.25"
									stroke-dasharray="4 3"
								/>
								<text
									x="14"
									y="20"
									fill="#eaf0f6"
									font-size="11"
									font-weight="600"
								>
									{grp.total} {grp.total === 1 ? 'workstation' : 'workstations'} (collapsed)
								</text>
								<text x="14" y="36" fill="#8392a5" font-size="9.5" class="font-mono">
									{grp.online} online, {grp.synced} synced, {grp.switching} switching
								</text>
								<text x={NODE_W - 12} y="25" text-anchor="end" fill="#7ebae4" font-size="10" class="font-mono">
									Expand
								</text>
							</g>
						{:else if grp.children.length === 0}
							<g transform="translate({NODE_X}, {grp.summaryY})" opacity={focused ? 0.9 : 0.3}>
								<rect
									width={NODE_W}
									height={NODE_H}
									rx="4"
									fill="#0f131a"
									stroke="#202938"
									stroke-width="1"
									stroke-dasharray="4 4"
								/>
								<text
									x={NODE_W / 2}
									y={NODE_H / 2}
									text-anchor="middle"
									dominant-baseline="central"
									fill="#556477"
									font-size="11"
								>
									No nodes in group
								</text>
							</g>
						{:else}
							{#each grp.children as item (item.node.id)}
								{@const n = item.node}
								{@const nFocused = isNodeActive(n)}
								{@const isOnline = n.status === 'online'}
								{@const isSelected = selectedNodeId === n.id}
								{@const stroke = isSelected || hoveredNodeId === n.id
									? '#7ebae4'
									: item.isSwitching
										? '#543f1c'
										: isOnline
											? '#1f4b37'
											: '#202938'}
								<g
									transform="translate({item.x}, {item.y})"
									role="button"
									tabindex="0"
									aria-label="Inspect node {n.hostname}"
									class="cursor-pointer outline-none"
									opacity={nFocused ? 1 : 0.35}
									onmouseenter={() => (hoveredNodeId = n.id)}
									onmouseleave={() => (hoveredNodeId = null)}
									onclick={() => handleNodeClick(n.id)}
									onkeydown={(e) => navigateOnKey(e, () => handleNodeClick(n.id))}
								>
									<rect
										width={NODE_W}
										height={NODE_H}
										rx="4"
										fill={isSelected ? '#132338' : '#141923'}
										stroke={stroke}
										stroke-width={isSelected ? 1.5 : 1.25}
									/>
									<circle
										cx="15"
										cy="18"
										r="3.25"
										fill={item.isSwitching ? '#d99b38' : isOnline ? '#38b27a' : '#4c5b6e'}
									/>
									<text x="26" y="21.5" fill="#eaf0f6" font-size="11.5" font-weight="600" class="font-mono">
										{truncate(n.hostname, 20)}
									</text>
									<text
										x={NODE_W - 12}
										y="21.5"
										text-anchor="end"
										fill={item.isSwitching ? '#d99b38' : '#7ebae4'}
										font-size="9.5"
										class="font-mono"
									>
										{truncate(shortGen(item.activeGen), 13)}
									</text>

									<!-- Mini CPU / RAM bars -->
									<text x="14" y="38" fill="#556477" font-size="9" class="font-mono">CPU</text>
									<rect x="38" y="33" width="54" height="3" rx="0.5" fill="#1d2633" />
									<rect
										x="38"
										y="33"
										width={Math.max(0, Math.min(54, (54 * item.cpuPct) / 100))}
										height="3"
										rx="0.5"
										fill={item.cpuPct >= 95 ? '#df5a5a' : item.cpuPct >= 85 ? '#d99b38' : '#7ebae4'}
									/>
									<text x="98" y="38" fill="#8392a5" font-size="9" class="font-mono">{item.cpuPct}%</text>

									<text x="140" y="38" fill="#556477" font-size="9" class="font-mono">RAM</text>
									<rect x="164" y="33" width="54" height="3" rx="0.5" fill="#1d2633" />
									<rect
										x="164"
										y="33"
										width={Math.max(0, Math.min(54, (54 * item.ramPct) / 100))}
										height="3"
										rx="0.5"
										fill={item.ramPct >= 95 ? '#df5a5a' : item.ramPct >= 85 ? '#d99b38' : '#7ebae4'}
									/>
									<text x="224" y="38" fill="#8392a5" font-size="9" class="font-mono">{item.ramPct}%</text>

									<text
										x={NODE_W - 12}
										y="38"
										text-anchor="end"
										fill={item.isSwitching ? '#d99b38' : isOnline ? '#38b27a' : '#556477'}
										font-size="9"
										class="font-mono"
									>
										{item.isSwitching ? 'switching' : isOnline ? 'online' : 'offline'}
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
