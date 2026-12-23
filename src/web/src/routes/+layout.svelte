<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import './layout.css';
	import favicon from '#lib/assets/favicon.svg';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getHealth } from '#lib/api.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	let health = $state<{ status: string; version: string }>({
		status: 'checking',
		version: '-'
	});
	let showBindHelper = $state(false);
	let copied = $state(false);

	const hostOrigin = $derived(
		typeof window !== 'undefined' ? window.location.origin : 'http://127.0.0.1:8080'
	);

	const pathname = $derived(page.url.pathname);
	const isFleetActive = $derived(pathname === '/' || pathname.startsWith('/nodes'));
	const isGroupsActive = $derived(pathname.startsWith('/groups'));
	const isAuditActive = $derived(pathname.startsWith('/audit'));

	async function checkHealth() {
		try {
			const res = await getHealth();
			health = { status: res.status, version: res.version };
		} catch {
			health = { status: 'unreachable', version: '-' };
		}
	}

	async function copyBindCmd() {
		try {
			await navigator.clipboard.writeText(`dnode bind --server ${hostOrigin}`);
			copied = true;
			setTimeout(() => {
				copied = false;
			}, 1500);
		} catch {
			// clipboard unavailable
		}
	}

	onMount(() => {
		checkHealth();
		const timer = setInterval(checkHealth, 5000);
		return () => clearInterval(timer);
	});
</script>

<svelte:head>
	<title>Deskix</title>
	<link rel="icon" href={favicon} />
</svelte:head>

<div class="min-h-screen bg-background text-foreground">
	<header class="border-b bg-black">
		<div class="mx-auto flex max-w-6xl items-center justify-between px-6 py-3">
			<div class="flex items-center gap-6">
				<div class="flex items-center gap-3">
					<a href="/" class="text-lg font-bold tracking-tight">Deskix</a>
					<span
						class="inline-flex items-center gap-1.5 border px-2 py-0.5 font-mono text-[11px] text-muted-foreground"
					>
						<span
							class="h-1.5 w-1.5 rounded-full {health.status === 'ok'
								? 'bg-emerald-500'
								: health.status === 'checking'
									? 'bg-amber-500'
									: 'bg-red-500'}"
						></span>
						{health.status === 'ok' ? `v${health.version}` : health.status}
					</span>
				</div>

				<nav class="flex items-center gap-1">
					<a
						href="/"
						class="border-b-2 px-2.5 py-1.5 text-xs transition-colors {isFleetActive
							? 'border-foreground text-foreground'
							: 'border-transparent text-muted-foreground hover:text-foreground'}"
					>
						Fleet
					</a>
					<a
						href="/groups"
						class="border-b-2 px-2.5 py-1.5 text-xs transition-colors {isGroupsActive
							? 'border-foreground text-foreground'
							: 'border-transparent text-muted-foreground hover:text-foreground'}"
					>
						Groups
					</a>
					<a
						href="/audit"
						class="border-b-2 px-2.5 py-1.5 text-xs transition-colors {isAuditActive
							? 'border-foreground text-foreground'
							: 'border-transparent text-muted-foreground hover:text-foreground'}"
					>
						Audit
					</a>
				</nav>
			</div>

			<Button variant="outline" size="sm" onclick={() => (showBindHelper = !showBindHelper)}>
				{showBindHelper ? 'Close' : '+ Bind Node'}
			</Button>
		</div>

		{#if showBindHelper}
			<div class="border-t bg-[#050505]">
				<div class="mx-auto flex max-w-6xl flex-col gap-2 px-6 py-3 sm:flex-row sm:items-center sm:justify-between">
					<div class="min-w-0 space-y-1">
						<pre class="overflow-x-auto border bg-black px-3 py-1.5 font-mono text-xs">dnode bind --server {hostOrigin}</pre>
						<p class="font-mono text-[11px] text-muted-foreground">
							QEMU gateway: http://10.0.2.2:8080
						</p>
					</div>
					<Button variant="outline" size="xs" onclick={copyBindCmd}>
						{copied ? 'Copied' : 'Copy'}
					</Button>
				</div>
			</div>
		{/if}
	</header>

	<main class="mx-auto max-w-6xl px-6 py-6">
		{@render children()}
	</main>
</div>
