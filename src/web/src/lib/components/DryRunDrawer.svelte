<script lang="ts">
	import { evalPolicy } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { diffPolicies } from '#lib/policy.js';
	import type { EvalDiffView, NodeView, Policy } from '#lib/types.js';

	interface Props {
		open: boolean;
		targetType: 'group' | 'node';
		targetId: string;
		targetName: string;
		savedPolicy: Policy;
		draftPolicy: Policy;
		savedCustomNix: string;
		draftCustomNix: string;
		savedHardwareNix?: string;
		draftHardwareNix?: string;
		savedChannel?: string;
		draftChannel?: string;
		affectedNodes: NodeView[];
		onClose: () => void;
		onExecuteBuild: (opts: {
			label: string;
			deploy: boolean;
			canaryNodeIds?: string[];
		}) => Promise<void>;
	}

	let {
		open,
		targetType,
		targetId,
		targetName,
		savedPolicy,
		draftPolicy,
		savedCustomNix,
		draftCustomNix,
		savedHardwareNix,
		draftHardwareNix,
		savedChannel,
		draftChannel,
		affectedNodes,
		onClose,
		onExecuteBuild
	}: Props = $props();

	let evaluating = $state(false);
	let evalResult = $state<EvalDiffView | null>(null);
	let evalError = $state<string | null>(null);
	let label = $state('');
	let rolloutMode = $state<'full' | 'canary'>('full');
	let canarySelected = $state<string[]>([]);
	let executing = $state(false);
	let execError = $state<string | null>(null);

	const diff = $derived(
		diffPolicies(savedPolicy, draftPolicy, {
			beforeCustom: savedCustomNix,
			afterCustom: draftCustomNix,
			beforeHardware: savedHardwareNix,
			afterHardware: draftHardwareNix,
			beforeChannel: savedChannel,
			afterChannel: draftChannel
		})
	);

	const onlineCount = $derived(affectedNodes.filter((n) => n.status === 'online').length);
	const offlineCount = $derived(affectedNodes.length - onlineCount);

	const hasEvalErrors = $derived(
		Boolean(evalError) || (evalResult !== null && evalResult.errors.length > 0)
	);

	const deployBlockedByHardware = $derived(
		evalResult !== null &&
			evalResult.warnings.some(
				(w) => w.toLowerCase().includes('deploy blocked') || w.toLowerCase().includes('heterogeneous')
			)
	);

	const canaryDisabled = $derived(
		targetType === 'group' && rolloutMode === 'canary' && canarySelected.length === 0
	);

	async function runEval() {
		evaluating = true;
		evalError = null;
		evalResult = null;
		try {
			evalResult = await evalPolicy({
				target_type: targetType,
				target_id: targetId,
				policy: draftPolicy,
				custom_nix: draftCustomNix,
				...(draftHardwareNix !== undefined && draftHardwareNix !== savedHardwareNix
					? { hardware_nix: draftHardwareNix }
					: {}),
				...(draftChannel !== undefined ? { channel: draftChannel } : {})
			});
		} catch (e) {
			evalError = e instanceof Error ? e.message : 'eval failed';
		} finally {
			evaluating = false;
		}
	}

	$effect(() => {
		if (open) {
			execError = null;
			void runEval();
		}
	});

	function setRolloutMode(mode: 'full' | 'canary') {
		rolloutMode = mode;
		if (mode === 'canary' && canarySelected.length === 0 && affectedNodes.length > 0) {
			const preferred = affectedNodes.find((n) => n.status === 'online') ?? affectedNodes[0];
			canarySelected = [preferred.id];
		}
	}

	function toggleCanaryNode(id: string) {
		if (canarySelected.includes(id)) {
			canarySelected = canarySelected.filter((x) => x !== id);
		} else {
			canarySelected = [...canarySelected, id];
		}
	}

	async function submit(deploy: boolean) {
		executing = true;
		execError = null;
		try {
			const canaryNodeIds =
				deploy && targetType === 'group' && rolloutMode === 'canary'
					? [...canarySelected]
					: undefined;
			await onExecuteBuild({
				label: label.trim(),
				deploy,
				canaryNodeIds
			});
			label = '';
			onClose();
		} catch (e) {
			execError = e instanceof Error ? e.message : 'build failed';
		} finally {
			executing = false;
		}
	}
</script>

{#if open}
	<!-- svelte-ignore a11y_click_events_have_key_events -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="fixed inset-0 z-50 flex justify-end bg-black/80"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex h-full w-full max-w-lg flex-col border-l bg-[#050505]"
			role="dialog"
			aria-modal="true"
			aria-label="Dry Run"
			tabindex="-1"
		>
			<div class="flex items-center justify-between border-b bg-black px-4 py-3">
				<div>
					<h2 class="text-sm font-semibold">Dry Run</h2>
					<div class="font-mono text-[11px] text-muted-foreground">
						{targetType}: {targetName}
					</div>
				</div>
				<div class="flex items-center gap-2">
					<Button variant="outline" size="xs" disabled={evaluating} onclick={runEval}>
						Re-run
					</Button>
					<Button variant="ghost" size="xs" onclick={onClose}>Close</Button>
				</div>
			</div>

			<div class="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
				<section class="space-y-2 border bg-black p-3">
					<div class="flex items-center justify-between">
						<span class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
							Affected Nodes
						</span>
						<span class="font-mono text-xs">
							{affectedNodes.length} {affectedNodes.length === 1 ? 'node' : 'nodes'},
							<span class="text-emerald-500">{onlineCount} online</span>,
							<span class="text-muted-foreground">{offlineCount} offline</span>
						</span>
					</div>
					{#if affectedNodes.length > 0}
						<div class="flex flex-wrap gap-1.5">
							{#each affectedNodes as n (n.id)}
								<span class="inline-flex items-center gap-1.5 border px-2 py-0.5 font-mono text-[11px]">
									<span
										class="h-1.5 w-1.5 rounded-full {n.status === 'online'
											? 'bg-emerald-500'
											: 'bg-neutral-600'}"
									></span>
									{n.hostname}
									<span
										class="text-[10px] {n.status === 'online'
											? 'text-emerald-500'
											: 'text-neutral-500'}"
									>
										{n.status}
									</span>
								</span>
							{/each}
						</div>
					{/if}
				</section>

				<section class="space-y-2 border bg-black p-3">
					<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						Changes
					</span>
					{#if !diff.hasChanges}
						<div class="font-mono text-xs text-muted-foreground">No unsaved changes.</div>
					{:else}
						<div class="space-y-1 font-mono text-xs">
							{#if diff.channelChange}
								<div>
									<span class="text-muted-foreground">channel:</span>
									<span class="text-red-500">{diff.channelChange.before}</span>
									→ <span class="text-emerald-500">{diff.channelChange.after}</span>
								</div>
							{/if}
							{#if diff.hostnameChange}
								<div>
									<span class="text-muted-foreground">hostname:</span>
									<span class="text-red-500">{diff.hostnameChange.before}</span>
									→ <span class="text-emerald-500">{diff.hostnameChange.after}</span>
								</div>
							{/if}
							{#each diff.addedApps as a (`+app:${a}`)}
								<div class="text-emerald-500">+ app {a}</div>
							{/each}
							{#each diff.removedApps as a (`-app:${a}`)}
								<div class="text-red-500">- app {a}</div>
							{/each}
							{#each diff.addedFlatpaks as a (`+fp:${a}`)}
								<div class="text-emerald-500">+ flatpak {a}</div>
							{/each}
							{#each diff.removedFlatpaks as a (`-fp:${a}`)}
								<div class="text-red-500">- flatpak {a}</div>
							{/each}
							{#each diff.firewallChanges as c (c.label)}
								<div>
									<span class="text-muted-foreground">{c.label}:</span>
									<span class="text-red-500">{c.before}</span>
									→ <span class="text-emerald-500">{c.after}</span>
								</div>
							{/each}
							{#each diff.addedTcpPorts as p (`+tcp:${p}`)}
								<div class="text-emerald-500">+ tcp/{p}</div>
							{/each}
							{#each diff.removedTcpPorts as p (`-tcp:${p}`)}
								<div class="text-red-500">- tcp/{p}</div>
							{/each}
							{#each diff.addedUdpPorts as p (`+udp:${p}`)}
								<div class="text-emerald-500">+ udp/{p}</div>
							{/each}
							{#each diff.removedUdpPorts as p (`-udp:${p}`)}
								<div class="text-red-500">- udp/{p}</div>
							{/each}
							{#each diff.sshChanges as c (c.label)}
								<div>
									<span class="text-muted-foreground">{c.label}:</span>
									<span class="text-red-500">{c.before}</span>
									→ <span class="text-emerald-500">{c.after}</span>
								</div>
							{/each}
							{#each diff.stabilityChanges as c (c.label)}
								<div>
									<span class="text-muted-foreground">{c.label}:</span>
									<span class="text-red-500">{c.before}</span>
									→ <span class="text-emerald-500">{c.after}</span>
								</div>
							{/each}
							{#each diff.gpuChanges as c (c.label)}
								<div>
									<span class="text-muted-foreground">{c.label}:</span>
									<span class="text-red-500">{c.before}</span>
									→ <span class="text-emerald-500">{c.after}</span>
								</div>
							{/each}
							{#if diff.customNixChanged}
								<div class="text-amber-400">~ custom.nix modified</div>
							{/if}
							{#if diff.hardwareNixChanged}
								<div class="text-amber-400">~ hardware.nix modified</div>
							{/if}
						</div>
					{/if}
				</section>

				<section class="space-y-2 border bg-black p-3">
					<div class="flex items-center justify-between">
						<span class="font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
							Nix Eval
						</span>
						{#if evaluating}
							<span class="font-mono text-[11px] text-amber-400">evaluating…</span>
						{:else if hasEvalErrors}
							<span class="border border-red-500/40 px-1.5 py-0 font-mono text-[10px] text-red-500">
								Error
							</span>
						{:else if evalResult}
							<span class="border border-emerald-500/40 px-1.5 py-0 font-mono text-[10px] text-emerald-500">
								Eval OK
							</span>
						{/if}
					</div>

					{#if evalError}
						<div class="font-mono text-xs text-red-500">{evalError}</div>
					{:else if evalResult && evalResult.errors.length > 0}
						<div class="space-y-1">
							{#each evalResult.errors as err, idx (idx)}
								<div class="font-mono text-xs text-red-500">{err}</div>
							{/each}
						</div>
					{:else if evalResult}
						{#if evalResult.warnings && evalResult.warnings.length > 0}
							<div class="space-y-1 border border-amber-500/40 bg-[#050505] px-2.5 py-2">
								{#each evalResult.warnings as w, idx (idx)}
									<div class="font-mono text-[11px] text-amber-400">{w}</div>
								{/each}
							</div>
						{/if}
						<div class="grid grid-cols-2 gap-x-4 gap-y-1.5 font-mono text-xs">
							<span class="text-muted-foreground">hostname</span>
							<span>{evalResult.hostname}</span>
							<span class="text-muted-foreground">packages</span>
							<span>{evalResult.apps.length}</span>
							<span class="text-muted-foreground">tcp ports</span>
							<span>{evalResult.tcp_ports.join(', ') || 'none'}</span>
							<span class="text-muted-foreground">udp ports</span>
							<span>{evalResult.udp_ports.join(', ') || 'none'}</span>
							<span class="text-muted-foreground">ssh</span>
							<span>{evalResult.ssh_enabled ? 'enabled' : 'disabled'}</span>
							<span class="text-muted-foreground">gc</span>
							<span>{evalResult.gc_options || '-'}</span>
							<span class="text-muted-foreground">boot limit</span>
							<span>{evalResult.configuration_limit}</span>
						</div>
					{/if}
				</section>

				<section class="space-y-3 border bg-black p-3">
					<span class="block font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
						Rollout
					</span>

					<label class="block space-y-1">
						<span class="font-mono text-[11px] text-muted-foreground">Label (optional)</span>
						<input
							type="text"
							bind:value={label}
							placeholder="enable firewall 443"
							class="h-8 w-full border bg-[#050505] px-2.5 font-mono text-xs outline-none focus:border-ring"
						/>
					</label>

					{#if targetType === 'group' && affectedNodes.length > 0}
						<div class="space-y-2">
							<div class="flex items-center border">
								<button
									type="button"
									class="flex-1 px-2.5 py-1 font-mono text-xs {rolloutMode === 'full'
										? 'bg-primary text-primary-foreground'
										: 'text-muted-foreground hover:text-foreground'}"
									onclick={() => setRolloutMode('full')}
								>
									Full Group ({affectedNodes.length})
								</button>
								<button
									type="button"
									class="flex-1 px-2.5 py-1 font-mono text-xs {rolloutMode === 'canary'
										? 'bg-primary text-primary-foreground'
										: 'text-muted-foreground hover:text-foreground'}"
									onclick={() => setRolloutMode('canary')}
								>
									Canary
								</button>
							</div>

							{#if rolloutMode === 'canary'}
								<div class="max-h-40 space-y-1 overflow-y-auto border bg-[#050505] p-2">
									{#each affectedNodes as n (n.id)}
										<label class="flex cursor-pointer items-center justify-between gap-2 px-1.5 py-1 font-mono text-xs hover:bg-accent">
											<span class="flex items-center gap-2">
												<input
													type="checkbox"
													checked={canarySelected.includes(n.id)}
													onchange={() => toggleCanaryNode(n.id)}
													class="h-3.5 w-3.5 accent-white"
												/>
												{n.hostname}
											</span>
											<span
												class="text-[10px] {n.status === 'online'
													? 'text-emerald-500'
													: 'text-muted-foreground'}"
											>
												{n.status}
											</span>
										</label>
									{/each}
								</div>
							{/if}
						</div>
					{/if}
				</section>

				{#if execError}
					<div class="border border-destructive/40 px-3 py-2 font-mono text-xs text-destructive">
						{execError}
					</div>
				{/if}
			</div>

			<div class="flex flex-wrap items-center justify-end gap-2 border-t bg-black px-4 py-3">
				<Button
					variant="outline"
					size="sm"
					disabled={evaluating || hasEvalErrors || executing}
					onclick={() => submit(false)}
				>
					Save & Build
				</Button>
				<Button
					size="sm"
					disabled={evaluating || hasEvalErrors || executing || canaryDisabled || deployBlockedByHardware}
					onclick={() => submit(true)}
				>
					{#if executing}
						Starting…
					{:else if targetType === 'group' && rolloutMode === 'canary'}
						Build & Canary Deploy ({canarySelected.length})
					{:else}
						Save, Build & Deploy
					{/if}
				</Button>
			</div>
		</div>
	</div>
{/if}
