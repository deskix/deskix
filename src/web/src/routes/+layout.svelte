<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import './layout.css';
	import AccountModal from '#lib/components/AccountModal.svelte';
	import DeskixMark from '#lib/components/DeskixMark.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { headerState } from '#lib/header.svelte.js';
	import CaretLeftIcon from 'phosphor-svelte/lib/CaretLeftIcon';
	import CaretRightIcon from 'phosphor-svelte/lib/CaretRightIcon';
	import CubeIcon from 'phosphor-svelte/lib/CubeIcon';
	import GraphIcon from 'phosphor-svelte/lib/GraphIcon';
	import PulseIcon from 'phosphor-svelte/lib/PulseIcon';
	import SignOutIcon from 'phosphor-svelte/lib/SignOutIcon';
	import StackIcon from 'phosphor-svelte/lib/StackIcon';
	import UserIcon from 'phosphor-svelte/lib/UserIcon';
	import {
		getAuthStatus,
		getHealth,
		listBindings,
		listNodes,
		login,
		logout,
		onUnauthorized,
		setupAdmin
	} from '#lib/api.js';
	import type { AuthStatus, NodeView } from '#lib/types.js';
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

	let railNodes = $state<NodeView[]>([]);
	let pendingCount = $state(0);

	let showAccount = $state(false);
	let railCollapsed = $state(false);

	const pathname = $derived(page.url.pathname);
	const isFleetActive = $derived(pathname === '/' || pathname.startsWith('/nodes'));
	const isGroupsActive = $derived(pathname.startsWith('/groups'));
	const isOrgActive = $derived(pathname.startsWith('/org'));
	const isAuditActive = $derived(pathname.startsWith('/audit'));
	const onlineCount = $derived(railNodes.filter((n) => n.status === 'online').length);
	const sectionLabel = $derived(
		isGroupsActive ? 'Groups' : isOrgActive ? 'Organization' : isAuditActive ? 'Audit' : 'Fleet'
	);
	const sectionHref = $derived(
		isGroupsActive ? '/groups' : isOrgActive ? '/org' : isAuditActive ? '/audit' : '/'
	);
	const specVersion = $derived(health.status === 'ok' ? `v${health.version}` : 'v0.3.0');

	async function checkHealth() {
		try {
			const res = await getHealth();
			health = { status: res.status, version: res.version };
		} catch {
			health = { status: 'unreachable', version: '-' };
		}
	}

	async function refreshRail() {
		if (!auth.authenticated) return;
		try {
			const [nodes, bindings] = await Promise.all([listNodes(), listBindings()]);
			railNodes = nodes;
			pendingCount = bindings.length;
		} catch {
			// keep existing counts on transient error
		}
	}

	async function refreshAuth() {
		try {
			auth = await getAuthStatus();
			authError = null;
			if (auth.authenticated) {
				void refreshRail();
			}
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
			void refreshRail();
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
			void refreshRail();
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
			railNodes = [];
			pendingCount = 0;
			auth = { setup_required: false, authenticated: false, username: null };
			authPassword = '';
			authError = null;
		}
	}

	onMount(() => {
		onUnauthorized(() => {
			if (!auth.setup_required) {
				railNodes = [];
				pendingCount = 0;
				auth = { setup_required: false, authenticated: false, username: null };
				showAccount = false;
			}
		});
		void checkHealth();
		void refreshAuth();
		const healthTimer = setInterval(() => void checkHealth(), 5000);
		const railTimer = setInterval(() => void refreshRail(), 3000);
		return () => {
			clearInterval(healthTimer);
			clearInterval(railTimer);
			onUnauthorized(null);
		};
	});
</script>

<svelte:head>
	<title>Deskix</title>
</svelte:head>

{#if authLoading}
	<div class="flex h-screen w-screen items-center justify-center bg-[#090a0c] text-[#7d8794]">
		<span class="font-mono text-xs">Loading...</span>
	</div>
{:else if auth.setup_required || !auth.authenticated}
	<div class="grid min-h-screen w-screen bg-[#090a0c] text-[#edf1f5] lg:grid-cols-[56%_44%]">
		<!-- Left chassis panel: orthogonal PCB/rack trace schematic -->
		<section class="relative flex flex-col justify-between overflow-hidden bg-[#090a0c] p-8 lg:p-12">
			<svg
				viewBox="0 0 800 900"
				preserveAspectRatio="xMidYMid slice"
				class="pointer-events-none absolute inset-0 h-full w-full opacity-[0.05]"
				aria-hidden="true"
			>
				<g fill="none" stroke="#edf1f5" stroke-width="1">
					<path d="M 0 120 H 180 L 220 160 H 420 V 320 H 560 L 600 280 H 800" />
					<path d="M 0 144 H 170 L 210 184 H 396 V 344 H 570 L 610 304 H 800" />
					<path d="M 80 0 V 220 L 140 280 V 520 H 320 L 360 480 H 520 V 640 H 800" />
					<path d="M 104 0 V 210 L 164 270 V 496 H 310 L 350 456 H 544 V 616 H 800" />
					<path d="M 280 0 V 96 L 320 136 H 640 V 410 L 680 450 H 800" />
					<path d="M 0 420 H 92 V 620 L 148 676 H 420 V 780 L 460 820 H 800" />
					<path d="M 0 740 H 240 V 560 H 460 V 740 H 620 L 660 700 V 900" />
					<path d="M 520 0 V 88 L 560 128 V 220 H 720 V 520 L 760 560 V 900" />
					<rect x="404" y="304" width="32" height="32" />
					<rect x="304" y="504" width="32" height="32" />
					<rect x="528" y="600" width="32" height="32" />
					<rect x="624" y="264" width="32" height="32" />
				</g>
				<g fill="#edf1f5">
					<rect x="178" y="118" width="4" height="4" />
					<rect x="418" y="158" width="4" height="4" />
					<rect x="418" y="318" width="4" height="4" />
					<rect x="558" y="318" width="4" height="4" />
					<rect x="138" y="518" width="4" height="4" />
					<rect x="318" y="518" width="4" height="4" />
					<rect x="518" y="478" width="4" height="4" />
					<rect x="518" y="638" width="4" height="4" />
					<rect x="638" y="134" width="4" height="4" />
					<rect x="638" y="408" width="4" height="4" />
					<rect x="238" y="558" width="4" height="4" />
					<rect x="458" y="558" width="4" height="4" />
					<rect x="458" y="738" width="4" height="4" />
					<rect x="718" y="218" width="4" height="4" />
					<rect x="718" y="518" width="4" height="4" />
					<rect x="90" y="418" width="4" height="4" />
					<rect x="90" y="618" width="4" height="4" />
					<rect x="418" y="674" width="4" height="4" />
				</g>
			</svg>

			<div class="relative z-10 hidden lg:block">
				<span class="font-mono text-[10px] tracking-[0.14em] text-[#515a66] uppercase">
					NixOS Control Plane
				</span>
			</div>

			<div class="relative z-10 mt-auto pt-12 lg:pt-0">
				<div class="flex items-center gap-2.5">
					<DeskixMark size={18} class="text-[#7ebae4]" />
					<span class="font-sans text-xl leading-none font-semibold tracking-tight text-[#edf1f5]">
						Deskix
					</span>
				</div>
				<p class="mt-2 text-sm text-[#7d8794]">Declarative fleet control</p>
				<div class="mt-5 font-mono text-[10px] tracking-[0.12em] text-[#515a66] uppercase">
					ED25519 / TMPFS SECRETS / 60S AUTO-ROLLBACK / {specVersion}
				</div>
			</div>
		</section>

		<!-- Right chassis panel: sign in / first-run setup -->
		<section class="flex flex-col justify-between border-t border-[#22262d] bg-[#0d0f12] p-8 lg:border-t-0 lg:border-l lg:p-12">
			<div class="my-auto w-full max-w-sm">
				<div class="instrument-frame rounded-[3px] border border-[#22262d] bg-[#101215] p-6">
					<h1 class="mb-5 font-sans text-xs font-semibold tracking-wide text-[#edf1f5]">
						{auth.setup_required ? 'Create admin account' : 'Sign in'}
					</h1>

					{#if auth.setup_required}
						<form class="space-y-4" onsubmit={handleSetup}>
							{#if authError}
								<div class="rounded-[2px] border border-[#522328] bg-[#1f1012] px-3 py-2 text-xs text-[#e05858]">
									{authError}
								</div>
							{/if}

							<label class="block space-y-1.5">
								<span class="block text-[11px] text-[#7d8794]">Username</span>
								<input
									type="text"
									bind:value={authUsername}
									autocomplete="username"
									required
									minlength="3"
									placeholder="admin"
									class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-3 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
								/>
							</label>

							<label class="block space-y-1.5">
								<span class="block text-[11px] text-[#7d8794]">Password</span>
								<input
									type="password"
									bind:value={authPassword}
									autocomplete="new-password"
									required
									minlength="8"
									placeholder="min 8 chars"
									class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-3 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
								/>
							</label>

							<label class="block space-y-1.5">
								<span class="block text-[11px] text-[#7d8794]">Confirm password</span>
								<input
									type="password"
									bind:value={authConfirm}
									autocomplete="new-password"
									required
									minlength="8"
									class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-3 font-mono text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
								/>
							</label>

							<Button type="submit" size="default" class="mt-1 w-full" disabled={authBusy}>
								{authBusy ? 'Creating account...' : 'Create account'}
							</Button>
						</form>
					{:else}
						<form class="space-y-4" onsubmit={handleLogin}>
							{#if authError}
								<div class="rounded-[2px] border border-[#522328] bg-[#1f1012] px-3 py-2 text-xs text-[#e05858]">
									{authError}
								</div>
							{/if}

							<label class="block space-y-1.5">
								<span class="block text-[11px] text-[#7d8794]">Username</span>
								<input
									type="text"
									bind:value={authUsername}
									autocomplete="username"
									required
									class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-3 font-mono text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
								/>
							</label>

							<label class="block space-y-1.5">
								<span class="block text-[11px] text-[#7d8794]">Password</span>
								<input
									type="password"
									bind:value={authPassword}
									autocomplete="current-password"
									required
									class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-3 font-mono text-xs text-[#edf1f5] outline-none focus:border-[#7ebae4]"
								/>
							</label>

							<Button type="submit" size="default" class="mt-1 w-full" disabled={authBusy}>
								{authBusy ? 'Signing in...' : 'Sign in'}
							</Button>
						</form>
					{/if}
				</div>
			</div>

			<div class="mt-8 flex w-full max-w-sm items-center justify-between border-t border-[#22262d] pt-4 font-mono text-[10px] text-[#7d8794]">
				<span class="inline-flex items-center gap-2">
					<span
						class="h-1.5 w-1.5 rounded-full {health.status === 'ok'
							? 'bg-[#34b87a]'
							: health.status === 'unreachable'
								? 'bg-[#e05858]'
								: 'bg-[#e0a038]'}"
					></span>
					<span class={health.status === 'unreachable' ? 'text-[#e05858]' : ''}>
						{health.status === 'ok'
							? `Connected / v${health.version}`
							: health.status === 'unreachable'
								? 'Unreachable / offline'
								: health.status}
					</span>
				</span>
			</div>
		</section>
	</div>
{:else}
	<div class="flex min-h-screen w-full bg-[#090a0c] text-[#edf1f5]">
		<aside
			class="sticky top-0 hidden h-screen shrink-0 flex-col border-r border-[#22262d] bg-[#101215] md:flex {railCollapsed
				? 'w-[56px]'
				: 'w-[208px]'}"
		>
			<div class="flex h-[44px] shrink-0 items-center border-b border-[#22262d] {railCollapsed ? 'justify-center px-2' : 'justify-between px-3.5'}">
				{#if !railCollapsed}
					<a href="/" class="flex min-w-0 items-center gap-2 font-sans text-[14px] font-semibold tracking-tight text-[#edf1f5]">
						<DeskixMark size={16} class="text-[#7ebae4]" />
						<span class="truncate">Deskix</span>
					</a>
				{/if}
				<button
					type="button"
					onclick={() => (railCollapsed = !railCollapsed)}
					class="flex h-6 w-6 cursor-pointer items-center justify-center rounded-[2px] text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]"
					title={railCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
					aria-label={railCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
				>
					{#if railCollapsed}
						<CaretRightIcon size={13} />
					{:else}
						<CaretLeftIcon size={13} />
					{/if}
				</button>
			</div>

			<nav class="flex flex-1 flex-col gap-1 p-2" aria-label="Primary">
				<a
					href="/"
					title="Fleet ({onlineCount}/{railNodes.length} online)"
					class="relative flex h-8 items-center rounded-[2px] border text-xs font-medium {railCollapsed
						? 'justify-center px-0'
						: 'justify-between px-2.5'} {isFleetActive
						? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
						: 'border-transparent text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]'}"
				>
					<span class="flex items-center gap-2.5">
						<GraphIcon size={16} class="shrink-0" />
						{#if !railCollapsed}
							<span>Fleet</span>
						{/if}
					</span>
					{#if !railCollapsed}
						<span class="flex items-center gap-1.5">
							{#if pendingCount > 0}
								<span class="rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-1 py-0 font-mono text-[9px] text-[#e0a038]">
									{pendingCount}
								</span>
							{/if}
							<span class="font-mono text-[10px] {isFleetActive ? 'text-[#7ebae4]' : 'text-[#515a66]'}">
								{onlineCount}/{railNodes.length}
							</span>
						</span>
					{:else if pendingCount > 0}
						<span class="absolute top-1 right-1 h-1.5 w-1.5 rounded-full bg-[#e0a038]"></span>
					{/if}
				</a>

				<a
					href="/groups"
					title="Groups"
					class="flex h-8 items-center rounded-[2px] border text-xs font-medium {railCollapsed
						? 'justify-center px-0'
						: 'gap-2.5 px-2.5'} {isGroupsActive
						? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
						: 'border-transparent text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]'}"
				>
					<StackIcon size={16} class="shrink-0" />
					{#if !railCollapsed}
						<span>Groups</span>
					{/if}
				</a>

				<a
					href="/org"
					title="Organization"
					class="flex h-8 items-center rounded-[2px] border text-xs font-medium {railCollapsed
						? 'justify-center px-0'
						: 'gap-2.5 px-2.5'} {isOrgActive
						? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
						: 'border-transparent text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]'}"
				>
					<CubeIcon size={16} class="shrink-0" />
					{#if !railCollapsed}
						<span>Organization</span>
					{/if}
				</a>

				<a
					href="/audit"
					title="Audit"
					class="flex h-8 items-center rounded-[2px] border text-xs font-medium {railCollapsed
						? 'justify-center px-0'
						: 'gap-2.5 px-2.5'} {isAuditActive
						? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
						: 'border-transparent text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]'}"
				>
					<PulseIcon size={16} class="shrink-0" />
					{#if !railCollapsed}
						<span>Audit</span>
					{/if}
				</a>
			</nav>

			<div class="space-y-1 border-t border-[#22262d] p-2">
				{#if !railCollapsed}
					<div class="flex items-center justify-between px-2.5 py-1 font-mono text-[10px] text-[#515a66]">
						<span class="inline-flex items-center gap-1.5">
							<span
								class="h-1.5 w-1.5 rounded-full {health.status === 'ok'
									? 'bg-[#34b87a]'
									: health.status === 'unreachable'
										? 'bg-[#e05858]'
										: 'bg-[#e0a038]'}"
							></span>
							<span class={health.status === 'unreachable' ? 'text-[#e05858]' : 'text-[#7d8794]'}>
								{health.status === 'ok' ? 'Connected' : health.status}
							</span>
						</span>
						{#if health.status === 'ok'}
							<span>v{health.version}</span>
						{/if}
					</div>
				{/if}

				<button
					type="button"
					title="Account ({auth.username ?? 'admin'})"
					class="relative flex h-8 w-full cursor-pointer items-center rounded-[2px] text-xs text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5] {railCollapsed
						? 'justify-center px-0'
						: 'justify-between px-2.5'}"
					onclick={() => (showAccount = true)}
				>
					<span class="flex min-w-0 items-center gap-2.5">
						<UserIcon size={15} class="shrink-0" />
						{#if !railCollapsed}
							<span class="truncate font-mono text-[11px]">{auth.username ?? 'admin'}</span>
						{/if}
					</span>
					{#if railCollapsed}
						<span
							class="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full {health.status === 'ok'
								? 'bg-[#34b87a]'
								: health.status === 'unreachable'
									? 'bg-[#e05858]'
									: 'bg-[#e0a038]'}"
						></span>
					{/if}
				</button>

				<button
					type="button"
					title="Sign out"
					aria-label="Sign out"
					class="flex h-8 w-full cursor-pointer items-center rounded-[2px] text-xs text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#e05858] {railCollapsed
						? 'justify-center px-0'
						: 'gap-2.5 px-2.5'}"
					onclick={handleSignOut}
				>
					<SignOutIcon size={15} class="shrink-0" />
					{#if !railCollapsed}
						<span>Sign out</span>
					{/if}
				</button>
			</div>
		</aside>

		<div class="flex min-w-0 flex-1 flex-col">
			<header class="sticky top-0 z-30 flex h-[44px] shrink-0 items-center justify-between gap-3 border-b border-[#22262d] bg-[#101215] px-5">
				<div class="flex min-w-0 items-center gap-3">
					<a href="/" class="flex shrink-0 items-center gap-1.5 font-sans text-[14px] font-semibold tracking-tight text-[#edf1f5] md:hidden">
						<DeskixMark size={15} class="text-[#7ebae4]" />
						<span>Deskix</span>
					</a>

					<div class="hidden min-w-0 items-center gap-2 text-xs md:flex">
						{#if headerState.crumbs.length > 0}
							{#each headerState.crumbs as crumb, i (`${i}:${crumb.label}`)}
								{#if i > 0}
									<span class="text-[#515a66]">/</span>
								{/if}
								{#if crumb.href && i < headerState.crumbs.length - 1}
									<a
										href={crumb.href}
										class="truncate text-[#7d8794] hover:text-[#7ebae4] {crumb.mono ? 'font-mono text-[11px]' : 'font-medium'}"
									>
										{crumb.label}
									</a>
								{:else}
									<span
										class="truncate text-[#edf1f5] {crumb.mono ? 'font-mono text-xs font-semibold' : 'font-semibold'}"
									>
										{crumb.label}
									</span>
								{/if}
							{/each}
						{:else}
							<a href={sectionHref} class="font-semibold text-[#edf1f5] hover:text-[#7ebae4]">
								{sectionLabel}
							</a>
						{/if}

						{#if headerState.statusDot}
							<span class="inline-flex shrink-0 items-center gap-1.5 text-[11px]">
								<span
									class="h-1.5 w-1.5 rounded-full {headerState.statusDot === 'switching'
										? 'bg-[#e0a038]'
										: headerState.statusDot === 'online'
											? 'bg-[#34b87a]'
											: 'bg-[#4d5663]'}"
								></span>
								{#if headerState.statusText}
									<span
										class="font-mono text-[10px] {headerState.statusDot === 'switching'
											? 'text-[#e0a038]'
											: headerState.statusDot === 'online'
												? 'text-[#34b87a]'
												: 'text-[#7d8794]'}"
									>
										{headerState.statusText}
									</span>
								{/if}
							</span>
						{/if}

						{#if headerState.badge}
							<span class="shrink-0 rounded-[2px] border border-[#22262d] bg-[#15181c] px-1.5 py-0 font-mono text-[10px] text-[#7d8794]">
								{headerState.badge}
							</span>
						{/if}

						{#if headerState.dirty}
							<span class="shrink-0 rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-1.5 py-0.5 text-[10px] font-medium text-[#e0a038]">
								Unsaved
							</span>
						{/if}

						{#if headerState.metrics}
							<span class="hidden h-3.5 w-px shrink-0 bg-[#22262d] lg:block" aria-hidden="true"></span>
							<div class="hidden min-w-0 items-center lg:flex">
								{@render headerState.metrics()}
							</div>
						{/if}
					</div>

					<nav class="flex items-center gap-1 overflow-x-auto md:hidden">
						<a
							href="/"
							class="rounded-[2px] px-2 py-1 text-xs font-medium {isFleetActive ? 'bg-[#101b29] text-[#7ebae4]' : 'text-[#7d8794]'}"
						>
							Fleet
						</a>
						<a
							href="/groups"
							class="rounded-[2px] px-2 py-1 text-xs font-medium {isGroupsActive ? 'bg-[#101b29] text-[#7ebae4]' : 'text-[#7d8794]'}"
						>
							Groups
						</a>
						<a
							href="/org"
							class="rounded-[2px] px-2 py-1 text-xs font-medium {isOrgActive ? 'bg-[#101b29] text-[#7ebae4]' : 'text-[#7d8794]'}"
						>
							Org
						</a>
						<a
							href="/audit"
							class="rounded-[2px] px-2 py-1 text-xs font-medium {isAuditActive ? 'bg-[#101b29] text-[#7ebae4]' : 'text-[#7d8794]'}"
						>
							Audit
						</a>
					</nav>
				</div>

				<div class="flex shrink-0 items-center gap-2">
					{#if headerState.actions}
						{@render headerState.actions()}
					{/if}
				</div>
			</header>

			<main class="flex min-w-0 flex-1 flex-col">
				{@render children()}
			</main>
		</div>
	</div>

	<AccountModal
		open={showAccount}
		username={auth.username ?? 'admin'}
		onClose={() => (showAccount = false)}
		onLoggedOutAll={() => {
			railNodes = [];
			pendingCount = 0;
			auth = { setup_required: false, authenticated: false, username: null };
			authPassword = '';
			authError = null;
		}}
	/>
{/if}
