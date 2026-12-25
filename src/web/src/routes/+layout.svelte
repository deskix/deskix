<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import './layout.css';
	import favicon from '#lib/assets/favicon.svg';
	import AccountModal from '#lib/components/AccountModal.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getAuthStatus, getHealth, login, logout, onUnauthorized, setupAdmin } from '#lib/api.js';
	import type { AuthStatus } from '#lib/types.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	let health = $state<{ status: string; version: string }>({
		status: 'checking',
		version: '-'
	});
	let auth = $state<AuthStatus>({
		setup_required: false,
		authenticated: false,
		username: null
	});
	let authLoading = $state(true);
	let authUsername = $state('');
	let authPassword = $state('');
	let authConfirm = $state('');
	let authError = $state<string | null>(null);
	let authBusy = $state(false);

	let showBindHelper = $state(false);
	let showAccount = $state(false);
	let copied = $state<'main' | 'qemu' | null>(null);

	const hostOrigin = $derived(
		typeof window !== 'undefined' ? window.location.origin : 'http://127.0.0.1:8080'
	);

	const pathname = $derived(page.url.pathname);
	const isFleetActive = $derived(pathname === '/' || pathname.startsWith('/nodes'));
	const isGroupsActive = $derived(pathname.startsWith('/groups'));
	const isOrgActive = $derived(pathname.startsWith('/org'));
	const isAuditActive = $derived(pathname.startsWith('/audit'));

	async function checkHealth() {
		try {
			const res = await getHealth();
			health = { status: res.status, version: res.version };
		} catch {
			health = { status: 'unreachable', version: '-' };
		}
	}

	async function refreshAuth() {
		try {
			auth = await getAuthStatus();
			authError = null;
		} catch {
			authError = 'Server unreachable.';
		} finally {
			authLoading = false;
		}
	}

	async function handleSetup(e: Event) {
		e.preventDefault();
		authError = null;
		if (authPassword.length < 8) {
			authError = 'Password must be at least 8 characters.';
			return;
		}
		if (authPassword !== authConfirm) {
			authError = 'Passwords do not match.';
			return;
		}
		authBusy = true;
		try {
			auth = await setupAdmin(authUsername.trim(), authPassword);
			authUsername = '';
			authPassword = '';
			authConfirm = '';
		} catch (err) {
			authError = err instanceof Error ? err.message : 'Setup failed.';
		} finally {
			authBusy = false;
		}
	}

	async function handleLogin(e: Event) {
		e.preventDefault();
		authError = null;
		authBusy = true;
		try {
			auth = await login(authUsername.trim(), authPassword);
			authPassword = '';
		} catch (err) {
			authError = err instanceof Error ? err.message : 'Sign in failed.';
		} finally {
			authBusy = false;
		}
	}

	async function handleSignOut() {
		try {
			await logout();
		} finally {
			showAccount = false;
			showBindHelper = false;
			auth = { setup_required: false, authenticated: false, username: null };
			authPassword = '';
			authError = null;
		}
	}

	async function copyBindCmd(cmd: string, which: 'main' | 'qemu') {
		try {
			await navigator.clipboard.writeText(cmd);
			copied = which;
			setTimeout(() => {
				if (copied === which) copied = null;
			}, 1500);
		} catch {
			// clipboard unavailable
		}
	}

	function onGlobalKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape' && showBindHelper) {
			showBindHelper = false;
		}
	}

	onMount(() => {
		onUnauthorized(() => {
			if (!auth.setup_required) {
				auth = { setup_required: false, authenticated: false, username: null };
				showAccount = false;
			}
		});
		void checkHealth();
		void refreshAuth();
		const timer = setInterval(() => void checkHealth(), 5000);
		return () => {
			clearInterval(timer);
			onUnauthorized(null);
		};
	});
</script>

<svelte:window onkeydown={onGlobalKeydown} />

<svelte:head>
	<title>Deskix</title>
	<link rel="icon" href={favicon} />
</svelte:head>

{#if authLoading}
	<div class="flex min-h-screen flex-col items-center justify-center bg-background text-foreground">
		<span class="text-xs text-muted-foreground">Loading...</span>
	</div>
{:else if auth.setup_required}
	<div class="flex min-h-screen flex-col bg-background text-foreground">
		<main class="flex flex-1 items-center justify-center px-4">
			<div class="w-full max-w-sm border bg-[#050505]">
				<div class="border-b bg-black px-5 py-4">
					<div class="text-lg font-bold tracking-tight">Deskix</div>
					<div class="mt-1 text-[11px] uppercase tracking-wider text-muted-foreground">
						Create Admin Account
					</div>
				</div>

				<form class="space-y-4 p-5" onsubmit={handleSetup}>
					{#if authError}
						<div class="border border-destructive/40 px-3 py-2 text-xs text-destructive">
							{authError}
						</div>
					{/if}

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Username</span>
						<input
							type="text"
							bind:value={authUsername}
							autocomplete="username"
							required
							minlength="3"
							placeholder="admin"
							class="h-9 w-full border bg-black px-3 text-xs outline-none focus:border-ring"
						/>
					</label>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Password</span>
						<input
							type="password"
							bind:value={authPassword}
							autocomplete="new-password"
							required
							minlength="8"
							placeholder="min 8 chars"
							class="h-9 w-full border bg-black px-3 text-xs outline-none focus:border-ring"
						/>
					</label>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Confirm Password</span>
						<input
							type="password"
							bind:value={authConfirm}
							autocomplete="new-password"
							required
							minlength="8"
							class="h-9 w-full border bg-black px-3 text-xs outline-none focus:border-ring"
						/>
					</label>

					<Button type="submit" class="w-full" disabled={authBusy}>
						{authBusy ? 'Creating...' : 'Create Account'}
					</Button>
				</form>
			</div>
		</main>

		<footer class="mx-auto flex w-full max-w-6xl justify-end px-6 py-3">
			<span
				class="font-mono text-[10px] {health.status === 'unreachable'
					? 'text-red-500/80'
					: 'text-neutral-600'}"
			>
				{health.status === 'ok' ? `v${health.version}` : health.status}
			</span>
		</footer>
	</div>
{:else if !auth.authenticated}
	<div class="flex min-h-screen flex-col bg-background text-foreground">
		<main class="flex flex-1 items-center justify-center px-4">
			<div class="w-full max-w-sm border bg-[#050505]">
				<div class="border-b bg-black px-5 py-4">
					<div class="text-lg font-bold tracking-tight">Deskix</div>
					<div class="mt-1 text-[11px] uppercase tracking-wider text-muted-foreground">
						Sign In
					</div>
				</div>

				<form class="space-y-4 p-5" onsubmit={handleLogin}>
					{#if authError}
						<div class="border border-destructive/40 px-3 py-2 text-xs text-destructive">
							{authError}
						</div>
					{/if}

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Username</span>
						<input
							type="text"
							bind:value={authUsername}
							autocomplete="username"
							required
							class="h-9 w-full border bg-black px-3 text-xs outline-none focus:border-ring"
						/>
					</label>

					<label class="block space-y-1">
						<span class="text-[11px] text-muted-foreground">Password</span>
						<input
							type="password"
							bind:value={authPassword}
							autocomplete="current-password"
							required
							class="h-9 w-full border bg-black px-3 text-xs outline-none focus:border-ring"
						/>
					</label>

					<Button type="submit" class="w-full" disabled={authBusy}>
						{authBusy ? 'Signing in...' : 'Sign In'}
					</Button>
				</form>
			</div>
		</main>

		<footer class="mx-auto flex w-full max-w-6xl justify-end px-6 py-3">
			<span
				class="font-mono text-[10px] {health.status === 'unreachable'
					? 'text-red-500/80'
					: 'text-neutral-600'}"
			>
				{health.status === 'ok' ? `v${health.version}` : health.status}
			</span>
		</footer>
	</div>
{:else}
	<div class="flex min-h-screen flex-col bg-background text-foreground">
		<header class="border-b bg-black">
			<div class="mx-auto flex max-w-6xl items-center justify-between px-6 py-3">
				<div class="flex items-center gap-6">
					<a href="/" class="text-lg font-bold tracking-tight">Deskix</a>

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
							href="/org"
							class="border-b-2 px-2.5 py-1.5 text-xs transition-colors {isOrgActive
								? 'border-foreground text-foreground'
								: 'border-transparent text-muted-foreground hover:text-foreground'}"
						>
							Org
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

				<div class="flex items-center gap-2">
					<Button variant="outline" size="sm" onclick={() => (showBindHelper = true)}>
						Bind a Node
					</Button>
					<Button variant="ghost" size="sm" onclick={() => (showAccount = true)}>
						{auth.username ?? 'Account'}
					</Button>
					<Button
						variant="ghost"
						size="sm"
						class="text-muted-foreground hover:text-foreground"
						onclick={handleSignOut}
					>
						Sign Out
					</Button>
				</div>
			</div>
		</header>

		<main class="mx-auto w-full max-w-6xl flex-1 px-6 py-6">
			{@render children()}
		</main>

		<footer class="mx-auto flex w-full max-w-6xl justify-end px-6 py-3">
			<span
				class="font-mono text-[10px] {health.status === 'unreachable'
					? 'text-red-500/80'
					: 'text-neutral-600'}"
			>
				{health.status === 'ok' ? `v${health.version}` : health.status}
			</span>
		</footer>
	</div>

	{#if showBindHelper}
		<!-- svelte-ignore a11y_click_events_have_key_events -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class="fixed inset-0 z-50 flex items-center justify-center bg-black/80 px-4"
			onclick={(e) => {
				if (e.target === e.currentTarget) showBindHelper = false;
			}}
		>
			<div
				class="w-full max-w-lg border bg-[#050505]"
				role="dialog"
				aria-modal="true"
				aria-label="Bind a Node"
				tabindex="-1"
			>
				<div class="flex items-center justify-between border-b bg-black px-4 py-3">
					<h2 class="text-sm font-semibold">Bind a Node</h2>
					<Button variant="ghost" size="xs" onclick={() => (showBindHelper = false)}>
						Close
					</Button>
				</div>

				<div class="space-y-4 p-4">
					<div class="space-y-2">
						<div class="text-xs text-muted-foreground">
							1. Run on the target NixOS machine:
						</div>
						<div class="flex items-center gap-2">
							<pre class="min-w-0 flex-1 overflow-x-auto border bg-black px-3 py-2 font-mono text-xs">deskix bind {hostOrigin}</pre>
							<Button
								variant="outline"
								size="xs"
								onclick={() => copyBindCmd(`deskix bind ${hostOrigin}`, 'main')}
							>
								{copied === 'main' ? 'Copied' : 'Copy'}
							</Button>
						</div>
					</div>

					<div class="text-xs text-muted-foreground">
						2. Match the 6-digit code printed in the terminal and approve the request on the <span class="text-foreground">Fleet</span> page.
					</div>

					<div class="flex items-center justify-between gap-2 border-t pt-3 text-[11px] text-muted-foreground">
						<span>QEMU VM: <code class="font-mono text-neutral-300">deskix bind http://10.0.2.2:8080</code></span>
						<Button
							variant="ghost"
							size="xs"
							onclick={() => copyBindCmd('deskix bind http://10.0.2.2:8080', 'qemu')}
						>
							{copied === 'qemu' ? 'Copied' : 'Copy'}
						</Button>
					</div>
				</div>
			</div>
		</div>
	{/if}

	<AccountModal
		open={showAccount}
		username={auth.username ?? 'admin'}
		onClose={() => (showAccount = false)}
		onLoggedOutAll={() => {
			auth = { setup_required: false, authenticated: false, username: null };
			authPassword = '';
			authError = null;
		}}
	/>
{/if}
