<script lang="ts">
	import { onMount } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';

	interface HardwareSummary {
		arch: string;
		cpu_model: string;
		cpu_cores: number;
		total_ram_mb: number;
		os_version: string;
	}

	interface NodeTelemetry {
		cpu_percent: number;
		ram_used_mb: number;
		ram_total_mb: number;
		disk_used_gb: number;
		disk_total_gb: number;
		uptime_secs: number;
		active_generation: string;
	}

	interface NodeView {
		id: string;
		hostname: string;
		group_id: string;
		public_key: string;
		hardware: HardwareSummary;
		current_store_path: string;
		desired_store_path: string;
		status: string;
		last_seen: number | null;
		telemetry: NodeTelemetry;
	}

	interface PendingBindingView {
		id: string;
		bind_code: string;
		hostname: string;
		public_key: string;
		hardware: HardwareSummary;
		expires_at: number;
		created_at: number;
	}

	interface GroupView {
		id: string;
		name: string;
		created_at: number;
	}

	let health = $state<{ status: string; version: string }>({
		status: 'checking',
		version: '-'
	});
	let nodes = $state<NodeView[]>([]);
	let bindings = $state<PendingBindingView[]>([]);
	let groups = $state<GroupView[]>([]);
	let selectedGroupByBind = $state<Record<string, string>>({});
	let showBindHelper = $state(false);
	let busyIds = $state<Record<string, boolean>>({});
	let errorMsg = $state<string | null>(null);

	const onlineCount = $derived(nodes.filter((n) => n.status === 'online').length);

	const hostOrigin = $derived(
		typeof window !== 'undefined' ? window.location.origin : 'http://127.0.0.1:8080'
	);

	async function refreshAll() {
		try {
			const [hRes, nRes, bRes, gRes] = await Promise.all([
				fetch('/api/health'),
				fetch('/api/nodes'),
				fetch('/api/bindings'),
				fetch('/api/groups')
			]);

			if (hRes.ok) health = await hRes.json();
			if (nRes.ok) nodes = await nRes.json();
			if (bRes.ok) {
				const list: PendingBindingView[] = await bRes.json();
				bindings = list;
				for (const b of list) {
					if (!selectedGroupByBind[b.id]) {
						selectedGroupByBind[b.id] = 'default';
					}
				}
			}
			if (gRes.ok) groups = await gRes.json();
			errorMsg = null;
		} catch {
			health = { status: 'unreachable', version: '-' };
		}
	}

	async function approveBinding(bindingId: string) {
		busyIds[bindingId] = true;
		try {
			const groupId = selectedGroupByBind[bindingId] || 'default';
			const res = await fetch(`/api/bindings/${bindingId}/approve`, {
				method: 'POST',
				headers: { 'Content-Type': 'application/json' },
				body: JSON.stringify({ group_id: groupId })
			});
			if (!res.ok) {
				const err = await res.json().catch(() => ({ error: 'Approve failed' }));
				errorMsg = err.error;
			}
			await refreshAll();
		} finally {
			busyIds[bindingId] = false;
		}
	}

	async function rejectBinding(bindingId: string) {
		busyIds[bindingId] = true;
		try {
			await fetch(`/api/bindings/${bindingId}/reject`, { method: 'POST' });
			await refreshAll();
		} finally {
			busyIds[bindingId] = false;
		}
	}

	async function unbindNode(node: NodeView) {
		if (!confirm(`Unbind "${node.hostname}"? Its agent will immediately disconnect.`)) return;
		busyIds[node.id] = true;
		try {
			await fetch(`/api/nodes/${node.id}`, { method: 'DELETE' });
			await refreshAll();
		} finally {
			busyIds[node.id] = false;
		}
	}

	function formatBindCode(code: string): string {
		return code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
	}

	function shortGen(path: string): string {
		if (!path || path === 'unmanaged') return path || '-';
		const name = path.split('/').pop() ?? path;
		return name.length > 28 ? `${name.slice(0, 14)}…${name.slice(-12)}` : name;
	}

	function formatUptime(secs: number): string {
		if (!secs) return '-';
		const h = Math.floor(secs / 3600);
		const m = Math.floor((secs % 3600) / 60);
		return h > 0 ? `${h}h ${m}m` : `${m}m`;
	}

	function pct(used: number, total: number): number {
		if (!total || total <= 0) return 0;
		return Math.min(100, Math.max(0, Math.round((used / total) * 100)));
	}

	onMount(() => {
		refreshAll();
		const timer = setInterval(refreshAll, 2000);
		return () => clearInterval(timer);
	});
</script>

<div class="min-h-screen bg-background text-foreground">
	<header class="border-b">
		<div class="mx-auto flex max-w-6xl items-center justify-between px-6 py-4">
			<div class="flex items-center gap-3">
				<span class="text-xl font-bold tracking-tight">Deskix</span>
				<span class="inline-flex items-center gap-1.5 rounded border px-2 py-0.5 font-mono text-xs text-muted-foreground">
					<span class="h-1.5 w-1.5 rounded-full {health.status === 'ok' ? 'bg-emerald-500' : 'bg-red-500'}"></span>
					{health.status === 'ok' ? `v${health.version}` : health.status}
				</span>
			</div>
			<Button variant="outline" size="sm" onclick={() => (showBindHelper = !showBindHelper)}>
				{showBindHelper ? 'Close' : '+ Bind Node'}
			</Button>
		</div>
	</header>

	<main class="mx-auto max-w-6xl space-y-6 px-6 py-6">
		{#if errorMsg}
			<div class="rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive">
				{errorMsg}
			</div>
		{/if}

		{#if showBindHelper}
			<Card.Root class="shadow-none">
				<Card.Header class="pb-3">
					<Card.Title class="text-sm font-medium">Bind Command</Card.Title>
				</Card.Header>
				<Card.Content class="space-y-2">
					<pre class="overflow-x-auto rounded border bg-black px-4 py-3 font-mono text-sm">dnode bind --server {hostOrigin}</pre>
					<p class="font-mono text-xs text-muted-foreground">QEMU VM host gateway: http://10.0.2.2:8080</p>
				</Card.Content>
			</Card.Root>
		{/if}

		<div class="grid gap-4 sm:grid-cols-3">
			<Card.Root class="shadow-none">
				<Card.Header class="pb-2">
					<Card.Description>Nodes</Card.Description>
					<Card.Title class="font-mono text-3xl font-bold">{nodes.length}</Card.Title>
				</Card.Header>
			</Card.Root>
			<Card.Root class="shadow-none">
				<Card.Header class="pb-2">
					<Card.Description>Online</Card.Description>
					<Card.Title class="font-mono text-3xl font-bold text-emerald-500">{onlineCount}</Card.Title>
				</Card.Header>
			</Card.Root>
			<Card.Root class="shadow-none">
				<Card.Header class="pb-2">
					<Card.Description>Pending</Card.Description>
					<Card.Title class="font-mono text-3xl font-bold {bindings.length > 0 ? 'text-amber-500' : ''}">
						{bindings.length}
					</Card.Title>
				</Card.Header>
			</Card.Root>
		</div>

		{#if bindings.length > 0}
			<Card.Root class="border-amber-500/40 shadow-none">
				<Card.Header class="pb-3">
					<Card.Title class="text-base">Bind Requests</Card.Title>
				</Card.Header>
				<Card.Content class="space-y-3">
					{#each bindings as b (b.id)}
						<div class="flex flex-col justify-between gap-4 rounded-md border bg-black p-4 sm:flex-row sm:items-center">
							<div class="space-y-1">
								<div class="flex items-center gap-3">
									<span class="font-semibold">{b.hostname}</span>
									<span class="rounded border border-amber-500/40 px-2.5 py-0.5 font-mono text-sm font-bold tracking-wider text-amber-400">
										{formatBindCode(b.bind_code)}
									</span>
								</div>
								<p class="font-mono text-xs text-muted-foreground">
									{b.hardware.os_version} • {b.hardware.arch} • {b.hardware.cpu_cores}c • {Math.round(b.hardware.total_ram_mb / 1024)}G
								</p>
							</div>

							<div class="flex flex-wrap items-center gap-2">
								<select
									bind:value={selectedGroupByBind[b.id]}
									class="h-9 rounded-md border bg-background px-3 text-sm"
								>
									{#each groups as g (g.id)}
										<option value={g.id}>{g.name}</option>
									{/each}
								</select>
								<Button
									size="sm"
									disabled={busyIds[b.id]}
									onclick={() => approveBinding(b.id)}
								>
									Approve
								</Button>
								<Button
									size="sm"
									variant="ghost"
									disabled={busyIds[b.id]}
									onclick={() => rejectBinding(b.id)}
								>
									Reject
								</Button>
							</div>
						</div>
					{/each}
				</Card.Content>
			</Card.Root>
		{/if}

		<Card.Root class="shadow-none">
			<Card.Header class="pb-3">
				<Card.Title class="text-base">Fleet</Card.Title>
			</Card.Header>
			<Card.Content>
				{#if nodes.length === 0}
					<div class="py-10 text-center font-mono text-xs text-muted-foreground">
						No nodes bound.
					</div>
				{:else}
					<Table.Root>
						<Table.Header>
							<Table.Row>
								<Table.Head>Node</Table.Head>
								<Table.Head>System</Table.Head>
								<Table.Head>CPU</Table.Head>
								<Table.Head>Memory</Table.Head>
								<Table.Head>Disk (/)</Table.Head>
								<Table.Head>Generation</Table.Head>
								<Table.Head class="text-right"></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each nodes as node (node.id)}
								{@const cpuPct = Math.min(100, Math.round(node.telemetry.cpu_percent))}
								{@const ramPct = pct(node.telemetry.ram_used_mb, node.telemetry.ram_total_mb)}
								{@const diskPct = pct(node.telemetry.disk_used_gb, node.telemetry.disk_total_gb)}
								<Table.Row>
									<Table.Cell>
										<div class="flex items-center gap-2.5">
											<span
												class="h-2 w-2 rounded-full {node.status === 'online'
													? 'bg-emerald-500'
													: 'bg-neutral-600'}"
											></span>
											<div>
												<div class="font-medium">{node.hostname}</div>
												<div class="font-mono text-xs text-muted-foreground">
													{node.group_id} • {formatUptime(node.telemetry.uptime_secs)}
												</div>
											</div>
										</div>
									</Table.Cell>

									<Table.Cell class="text-xs text-muted-foreground">
										<div class="text-foreground">{node.hardware.os_version}</div>
										<div class="font-mono">{node.hardware.cpu_cores}c • {node.hardware.arch}</div>
									</Table.Cell>

									<Table.Cell class="w-28">
										<div class="font-mono text-xs">{node.telemetry.cpu_percent.toFixed(1)}%</div>
										<div class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-neutral-800">
											<div
												class="h-full transition-all {cpuPct >= 85 ? 'bg-amber-500' : 'bg-neutral-300'}"
												style="width: {cpuPct}%"
											></div>
										</div>
									</Table.Cell>

									<Table.Cell class="w-36">
										<div class="font-mono text-xs">
											{node.telemetry.ram_used_mb} / {node.telemetry.ram_total_mb} MB
										</div>
										<div class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-neutral-800">
											<div
												class="h-full transition-all {ramPct >= 85 ? 'bg-amber-500' : 'bg-neutral-300'}"
												style="width: {ramPct}%"
											></div>
										</div>
									</Table.Cell>

									<Table.Cell class="w-36">
										<div class="font-mono text-xs">
											{node.telemetry.disk_used_gb.toFixed(1)} / {node.telemetry.disk_total_gb.toFixed(1)} GB
										</div>
										<div class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-neutral-800">
											<div
												class="h-full transition-all {diskPct >= 85 ? 'bg-red-500' : 'bg-neutral-300'}"
												style="width: {diskPct}%"
											></div>
										</div>
									</Table.Cell>

									<Table.Cell>
										<code
											title={node.telemetry.active_generation}
											class="rounded border bg-black px-2 py-0.5 font-mono text-xs text-neutral-300"
										>
											{shortGen(node.telemetry.active_generation)}
										</code>
									</Table.Cell>

									<Table.Cell class="text-right">
										<Button
											size="sm"
											variant="ghost"
											class="text-muted-foreground hover:text-destructive"
											disabled={busyIds[node.id]}
											onclick={() => unbindNode(node)}
										>
											Unbind
										</Button>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				{/if}
			</Card.Content>
		</Card.Root>
	</main>
</div>
