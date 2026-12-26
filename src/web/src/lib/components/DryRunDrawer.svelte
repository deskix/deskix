<script lang="ts">
	import { evalPolicy } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import ArrowClockwiseIcon from 'phosphor-svelte/lib/ArrowClockwiseIcon';
	import XIcon from 'phosphor-svelte/lib/XIcon';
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
		class="fixed inset-0 z-50 flex justify-end bg-[#050608]/80"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex h-full w-full max-w-lg flex-col border-l border-[#323944] bg-[#090a0c]"
			role="dialog"
			aria-modal="true"
			aria-label="Dry run"
			tabindex="-1"
		>
			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-5 py-3">
				<div>
					<h2 class="font-sans text-sm font-semibold text-[#edf1f5]">Dry run</h2>
					<div class="mt-0.5 font-mono text-[11px] text-[#7d8794]">
						{targetType} / {targetName}
					</div>
				</div>
				<div class="flex items-center gap-1.5">
					<Button variant="outline" size="xs" disabled={evaluating} onclick={runEval}>
						<ArrowClockwiseIcon size={12} />
						<span>Re-run</span>
					</Button>
					<Button variant="ghost" size="icon-xs" onclick={onClose} aria-label="Close">
						<XIcon size={14} />
					</Button>
				</div>
			</div>

			<div class="min-h-0 flex-1 divide-y divide-[#22262d] overflow-y-auto">
				<section class="space-y-2.5 bg-[#090a0c] px-5 py-4">
					<div class="flex items-center justify-between text-[11px]">
						<span class="font-medium text-[#7d8794]">Affected nodes</span>
						<span class="font-mono text-[#bcc4ce]">
							{affectedNodes.length} {affectedNodes.length === 1 ? 'node' : 'nodes'},
							<span class="text-[#34b87a]">{onlineCount} online</span>,
							<span class="text-[#7d8794]">{offlineCount} offline</span>
						</span>
					</div>
					{#if affectedNodes.length > 0}
						<div class="flex flex-wrap gap-1.5">
							{#each affectedNodes as n (n.id)}
								<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#22262d] bg-[#101215] px-2 py-0.5 font-mono text-[11px]">
									<span class="h-1.5 w-1.5 rounded-full {n.status === 'online' ? 'bg-[#34b87a]' : 'bg-[#4d5663]'}"></span>
									<span class="text-[#edf1f5]">{n.hostname}</span>
									<span class="text-[10px] {n.status === 'online' ? 'text-[#34b87a]' : 'text-[#7d8794]'}">{n.status}</span>
								</span>
							{/each}
						</div>
					{/if}
				</section>

				<section class="space-y-2.5 bg-[#090a0c] px-5 py-4">
					<span class="block text-[11px] font-medium text-[#7d8794]">Changes</span>
					{#if !diff.hasChanges}
						<div class="text-xs text-[#7d8794]">No unsaved changes.</div>
					{:else}
						<div class="space-y-1 font-mono text-xs">
							{#if diff.channelChange}
								<div>
									<span class="text-[#7d8794]">channel:</span>
									<span class="text-[#e05858]">{diff.channelChange.before}</span>
									-&gt; <span class="text-[#34b87a]">{diff.channelChange.after}</span>
								</div>
							{/if}
							{#if diff.hostnameChange}
								<div>
									<span class="text-[#7d8794]">hostname:</span>
									<span class="text-[#e05858]">{diff.hostnameChange.before}</span>
									-&gt; <span class="text-[#34b87a]">{diff.hostnameChange.after}</span>
								</div>
							{/if}
							{#each diff.addedApps as a (`+app:${a}`)}
								<div class="text-[#34b87a]">+ app {a}</div>
							{/each}
							{#each diff.removedApps as a (`-app:${a}`)}
								<div class="text-[#e05858]">- app {a}</div>
							{/each}
							{#each diff.firewallChanges as c (c.label)}
								<div>
									<span class="text-[#7d8794]">{c.label}:</span>
									<span class="text-[#e05858]">{c.before}</span>
									-&gt; <span class="text-[#34b87a]">{c.after}</span>
								</div>
							{/each}
							{#each diff.addedTcpPorts as p (`+tcp:${p}`)}
								<div class="text-[#34b87a]">+ tcp/{p}</div>
							{/each}
							{#each diff.removedTcpPorts as p (`-tcp:${p}`)}
								<div class="text-[#e05858]">- tcp/{p}</div>
							{/each}
							{#each diff.addedUdpPorts as p (`+udp:${p}`)}
								<div class="text-[#34b87a]">+ udp/{p}</div>
							{/each}
							{#each diff.removedUdpPorts as p (`-udp:${p}`)}
								<div class="text-[#e05858]">- udp/{p}</div>
							{/each}
							{#each diff.sshChanges as c (c.label)}
								<div>
									<span class="text-[#7d8794]">{c.label}:</span>
									<span class="text-[#e05858]">{c.before}</span>
									-&gt; <span class="text-[#34b87a]">{c.after}</span>
								</div>
							{/each}
							{#each diff.stabilityChanges as c (c.label)}
								<div>
									<span class="text-[#7d8794]">{c.label}:</span>
									<span class="text-[#e05858]">{c.before}</span>
									-&gt; <span class="text-[#34b87a]">{c.after}</span>
								</div>
							{/each}
							{#if diff.customNixChanged}
								<div class="text-[#e0a038]">~ custom.nix modified</div>
							{/if}
							{#if diff.hardwareNixChanged}
								<div class="text-[#e0a038]">~ hardware.nix modified</div>
							{/if}
						</div>
					{/if}
				</section>

				<section class="space-y-2.5 bg-[#090a0c] px-5 py-4">
					<div class="flex items-center justify-between text-[11px]">
						<span class="font-medium text-[#7d8794]">Nix Eval</span>
						{#if evaluating}
							<span class="font-mono text-[11px] text-[#7ebae4]">evaluating...</span>
						{:else if hasEvalErrors}
							<span class="rounded-[2px] border border-[#522328] bg-[#1f1012] px-1.5 py-0.5 text-[10px] font-medium text-[#e05858]">
								Error
							</span>
						{:else if evalResult}
							<span class="rounded-[2px] border border-[#1c4532] bg-[#0c1c15] px-1.5 py-0.5 text-[10px] font-medium text-[#34b87a]">
								Eval OK
							</span>
						{/if}
					</div>

					{#if evalError}
						<div class="font-mono text-xs text-[#e05858]">{evalError}</div>
					{:else if evalResult && evalResult.errors.length > 0}
						<div class="space-y-1">
							{#each evalResult.errors as err, idx (idx)}
								<div class="font-mono text-xs text-[#e05858]">{err}</div>
							{/each}
						</div>
					{:else if evalResult}
						{#if evalResult.warnings && evalResult.warnings.length > 0}
							<div class="space-y-1 rounded-[2px] border border-[#4d3a1a] bg-[#1c160b] px-2.5 py-2">
								{#each evalResult.warnings as w, idx (idx)}
									<div class="font-mono text-[11px] text-[#e0a038]">{w}</div>
								{/each}
							</div>
						{/if}
						<div class="grid grid-cols-2 gap-x-4 gap-y-1.5 font-mono text-xs">
							<span class="font-sans text-[#7d8794]">Hostname</span>
							<span class="text-[#edf1f5]">{evalResult.hostname}</span>
							<span class="font-sans text-[#7d8794]">Packages</span>
							<span class="text-[#edf1f5]">{evalResult.apps.length}</span>
							<span class="font-sans text-[#7d8794]">TCP ports</span>
							<span class="text-[#edf1f5]">{evalResult.tcp_ports.join(', ') || 'none'}</span>
							<span class="font-sans text-[#7d8794]">UDP ports</span>
							<span class="text-[#edf1f5]">{evalResult.udp_ports.join(', ') || 'none'}</span>
							<span class="font-sans text-[#7d8794]">SSH</span>
							<span class="text-[#edf1f5]">{evalResult.ssh_enabled ? 'enabled' : 'disabled'}</span>
							<span class="font-sans text-[#7d8794]">GC</span>
							<span class="text-[#edf1f5]">{evalResult.gc_options || '-'}</span>
							<span class="font-sans text-[#7d8794]">Boot limit</span>
							<span class="text-[#edf1f5]">{evalResult.configuration_limit}</span>
						</div>
					{/if}
				</section>

				<section class="space-y-3 bg-[#090a0c] px-5 py-4">
					<span class="block text-[11px] font-medium text-[#7d8794]">Rollout</span>

					<label class="block space-y-1">
						<span class="block text-[11px] text-[#7d8794]">Label (optional)</span>
						<input
							type="text"
							bind:value={label}
							placeholder="enable firewall 443"
							class="h-8 w-full rounded-[2px] border border-[#323944] bg-[#060708] px-2.5 font-mono text-xs text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:border-[#7ebae4]"
						/>
					</label>

					{#if targetType === 'group' && affectedNodes.length > 0}
						<div class="space-y-2">
							<div class="flex gap-0.5 rounded-[2px] border border-[#323944] bg-[#060708] p-0.5 text-[11px] font-medium">
								<button
									type="button"
									class="flex-1 cursor-pointer rounded-[2px] border px-2.5 py-1 {rolloutMode === 'full'
										? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
										: 'border-transparent text-[#7d8794] hover:text-[#edf1f5]'}"
									onclick={() => setRolloutMode('full')}
								>
									Full group ({affectedNodes.length})
								</button>
								<button
									type="button"
									class="flex-1 cursor-pointer rounded-[2px] border px-2.5 py-1 {rolloutMode === 'canary'
										? 'border-[#26466d] bg-[#101b29] text-[#7ebae4]'
										: 'border-transparent text-[#7d8794] hover:text-[#edf1f5]'}"
									onclick={() => setRolloutMode('canary')}
								>
									Canary
								</button>
							</div>

							{#if rolloutMode === 'canary'}
								<div class="max-h-40 space-y-1 overflow-y-auto rounded-[2px] border border-[#22262d] bg-[#060708] p-2">
									{#each affectedNodes as n (n.id)}
										<label class="flex cursor-pointer items-center justify-between gap-2 rounded-[2px] px-1.5 py-1 font-mono text-xs hover:bg-[#101b29]">
											<span class="flex items-center gap-2">
												<input
													type="checkbox"
													checked={canarySelected.includes(n.id)}
													onchange={() => toggleCanaryNode(n.id)}
													class="h-3.5 w-3.5 accent-[#4f80d8]"
												/>
												<span class="text-[#edf1f5]">{n.hostname}</span>
											</span>
											<span class="text-[10px] {n.status === 'online' ? 'text-[#34b87a]' : 'text-[#7d8794]'}">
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
					<div class="bg-[#1f1012] px-5 py-3 text-xs text-[#e05858]">
						{execError}
					</div>
				{/if}
			</div>

			<div class="flex flex-wrap items-center justify-end gap-2 border-t border-[#22262d] bg-[#101215] px-5 py-3">
				<Button variant="outline" size="sm" disabled={evaluating || hasEvalErrors || executing} onclick={() => submit(false)}>
					Save &amp; build
				</Button>
				<Button
					size="sm"
					disabled={evaluating || hasEvalErrors || executing || canaryDisabled || deployBlockedByHardware}
					onclick={() => submit(true)}
				>
					{#if executing}
						Starting...
					{:else if targetType === 'group' && rolloutMode === 'canary'}
						Build &amp; canary deploy ({canarySelected.length})
					{:else}
						Save, build &amp; deploy
					{/if}
				</Button>
			</div>
		</div>
	</div>
{/if}
