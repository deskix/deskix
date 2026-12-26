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
		class="fixed inset-0 z-50 flex justify-end bg-[#04060a]/80"
		onclick={(e) => {
			if (e.target === e.currentTarget) onClose();
		}}
	>
		<div
			class="flex h-full w-full max-w-lg flex-col border-l border-[#2c394d] bg-[#0b0e13]"
			role="dialog"
			aria-modal="true"
			aria-label="Dry run"
			tabindex="-1"
		>
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-5 py-3">
				<div>
					<h2 class="font-sans text-sm font-semibold text-[#eaf0f6]">Dry run</h2>
					<div class="mt-0.5 font-mono text-[11px] text-[#8392a5]">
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

			<div class="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
				<section class="space-y-2 rounded-[4px] border border-[#202938] bg-[#141923] p-3.5">
					<div class="flex items-center justify-between text-[11px]">
						<span class="font-medium text-[#8392a5]">Affected nodes</span>
						<span class="font-mono">
							{affectedNodes.length} {affectedNodes.length === 1 ? 'node' : 'nodes'},
							<span class="text-[#38b27a]">{onlineCount} online</span>,
							<span class="text-[#8392a5]">{offlineCount} offline</span>
						</span>
					</div>
					{#if affectedNodes.length > 0}
						<div class="flex flex-wrap gap-1.5">
							{#each affectedNodes as n (n.id)}
								<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#202938] bg-[#080a0e] px-2 py-0.5 font-mono text-[11px]">
									<span class="h-1.5 w-1.5 rounded-full {n.status === 'online' ? 'bg-[#38b27a]' : 'bg-[#4c5b6e]'}"></span>
									<span class="text-[#eaf0f6]">{n.hostname}</span>
									<span class="text-[10px] {n.status === 'online' ? 'text-[#38b27a]' : 'text-[#8392a5]'}">{n.status}</span>
								</span>
							{/each}
						</div>
					{/if}
				</section>

				<section class="space-y-2 rounded-[4px] border border-[#202938] bg-[#141923] p-3.5">
					<span class="block text-[11px] font-medium text-[#8392a5]">Changes</span>
					{#if !diff.hasChanges}
						<div class="text-xs text-[#8392a5]">No unsaved changes.</div>
					{:else}
						<div class="space-y-1 font-mono text-xs">
							{#if diff.channelChange}
								<div>
									<span class="text-[#8392a5]">channel:</span>
									<span class="text-[#df5a5a]">{diff.channelChange.before}</span>
									-&gt; <span class="text-[#38b27a]">{diff.channelChange.after}</span>
								</div>
							{/if}
							{#if diff.hostnameChange}
								<div>
									<span class="text-[#8392a5]">hostname:</span>
									<span class="text-[#df5a5a]">{diff.hostnameChange.before}</span>
									-&gt; <span class="text-[#38b27a]">{diff.hostnameChange.after}</span>
								</div>
							{/if}
							{#each diff.addedApps as a (`+app:${a}`)}
								<div class="text-[#38b27a]">+ app {a}</div>
							{/each}
							{#each diff.removedApps as a (`-app:${a}`)}
								<div class="text-[#df5a5a]">- app {a}</div>
							{/each}
							{#each diff.addedFlatpaks as a (`+fp:${a}`)}
								<div class="text-[#38b27a]">+ flatpak {a}</div>
							{/each}
							{#each diff.removedFlatpaks as a (`-fp:${a}`)}
								<div class="text-[#df5a5a]">- flatpak {a}</div>
							{/each}
							{#each diff.firewallChanges as c (c.label)}
								<div>
									<span class="text-[#8392a5]">{c.label}:</span>
									<span class="text-[#df5a5a]">{c.before}</span>
									-&gt; <span class="text-[#38b27a]">{c.after}</span>
								</div>
							{/each}
							{#each diff.addedTcpPorts as p (`+tcp:${p}`)}
								<div class="text-[#38b27a]">+ tcp/{p}</div>
							{/each}
							{#each diff.removedTcpPorts as p (`-tcp:${p}`)}
								<div class="text-[#df5a5a]">- tcp/{p}</div>
							{/each}
							{#each diff.addedUdpPorts as p (`+udp:${p}`)}
								<div class="text-[#38b27a]">+ udp/{p}</div>
							{/each}
							{#each diff.removedUdpPorts as p (`-udp:${p}`)}
								<div class="text-[#df5a5a]">- udp/{p}</div>
							{/each}
							{#each diff.sshChanges as c (c.label)}
								<div>
									<span class="text-[#8392a5]">{c.label}:</span>
									<span class="text-[#df5a5a]">{c.before}</span>
									-&gt; <span class="text-[#38b27a]">{c.after}</span>
								</div>
							{/each}
							{#each diff.stabilityChanges as c (c.label)}
								<div>
									<span class="text-[#8392a5]">{c.label}:</span>
									<span class="text-[#df5a5a]">{c.before}</span>
									-&gt; <span class="text-[#38b27a]">{c.after}</span>
								</div>
							{/each}
							{#each diff.gpuChanges as c (c.label)}
								<div>
									<span class="text-[#8392a5]">{c.label}:</span>
									<span class="text-[#df5a5a]">{c.before}</span>
									-&gt; <span class="text-[#38b27a]">{c.after}</span>
								</div>
							{/each}
							{#if diff.customNixChanged}
								<div class="text-[#d99b38]">~ custom.nix modified</div>
							{/if}
							{#if diff.hardwareNixChanged}
								<div class="text-[#d99b38]">~ hardware.nix modified</div>
							{/if}
						</div>
					{/if}
				</section>

				<section class="space-y-2 rounded-[4px] border border-[#202938] bg-[#141923] p-3.5">
					<div class="flex items-center justify-between text-[11px]">
						<span class="font-medium text-[#8392a5]">Nix Eval</span>
						{#if evaluating}
							<span class="font-mono text-[11px] text-[#7ebae4]">evaluating...</span>
						{:else if hasEvalErrors}
							<span class="rounded-[3px] border border-[#59262c] bg-[#221114] px-1.5 py-0.5 text-[10px] font-medium text-[#df5a5a]">
								Error
							</span>
						{:else if evalResult}
							<span class="rounded-[3px] border border-[#1f4b37] bg-[#0c1f17] px-1.5 py-0.5 text-[10px] font-medium text-[#38b27a]">
								Eval OK
							</span>
						{/if}
					</div>

					{#if evalError}
						<div class="font-mono text-xs text-[#df5a5a]">{evalError}</div>
					{:else if evalResult && evalResult.errors.length > 0}
						<div class="space-y-1">
							{#each evalResult.errors as err, idx (idx)}
								<div class="font-mono text-xs text-[#df5a5a]">{err}</div>
							{/each}
						</div>
					{:else if evalResult}
						{#if evalResult.warnings && evalResult.warnings.length > 0}
							<div class="space-y-1 rounded-[3px] border border-[#543f1c] bg-[#1e170b] px-2.5 py-2">
								{#each evalResult.warnings as w, idx (idx)}
									<div class="font-mono text-[11px] text-[#d99b38]">{w}</div>
								{/each}
							</div>
						{/if}
						<div class="grid grid-cols-2 gap-x-4 gap-y-1.5 font-mono text-xs">
							<span class="font-sans text-[#8392a5]">Hostname</span>
							<span class="text-[#eaf0f6]">{evalResult.hostname}</span>
							<span class="font-sans text-[#8392a5]">Packages</span>
							<span class="text-[#eaf0f6]">{evalResult.apps.length}</span>
							<span class="font-sans text-[#8392a5]">TCP ports</span>
							<span class="text-[#eaf0f6]">{evalResult.tcp_ports.join(', ') || 'none'}</span>
							<span class="font-sans text-[#8392a5]">UDP ports</span>
							<span class="text-[#eaf0f6]">{evalResult.udp_ports.join(', ') || 'none'}</span>
							<span class="font-sans text-[#8392a5]">SSH</span>
							<span class="text-[#eaf0f6]">{evalResult.ssh_enabled ? 'enabled' : 'disabled'}</span>
							<span class="font-sans text-[#8392a5]">GC</span>
							<span class="text-[#eaf0f6]">{evalResult.gc_options || '-'}</span>
							<span class="font-sans text-[#8392a5]">Boot limit</span>
							<span class="text-[#eaf0f6]">{evalResult.configuration_limit}</span>
						</div>
					{/if}
				</section>

				<section class="space-y-3 rounded-[4px] border border-[#202938] bg-[#141923] p-3.5">
					<span class="block text-[11px] font-medium text-[#8392a5]">Rollout</span>

					<label class="block space-y-1">
						<span class="block text-[11px] text-[#8392a5]">Label (optional)</span>
						<input
							type="text"
							bind:value={label}
							placeholder="enable firewall 443"
							class="h-8 w-full rounded-[3px] border border-[#2c394d] bg-[#080a0e] px-2.5 font-mono text-xs text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:border-[#7ebae4]"
						/>
					</label>

					{#if targetType === 'group' && affectedNodes.length > 0}
						<div class="space-y-2">
							<div class="flex gap-0.5 rounded-[3px] border border-[#2c394d] bg-[#080a0e] p-0.5 text-[11px] font-medium">
								<button
									type="button"
									class="flex-1 cursor-pointer rounded-[2px] px-2.5 py-1 {rolloutMode === 'full'
										? 'bg-[#5277c3] text-[#f5f9fd]'
										: 'text-[#8392a5] hover:text-[#eaf0f6]'}"
									onclick={() => setRolloutMode('full')}
								>
									Full group ({affectedNodes.length})
								</button>
								<button
									type="button"
									class="flex-1 cursor-pointer rounded-[2px] px-2.5 py-1 {rolloutMode === 'canary'
										? 'bg-[#5277c3] text-[#f5f9fd]'
										: 'text-[#8392a5] hover:text-[#eaf0f6]'}"
									onclick={() => setRolloutMode('canary')}
								>
									Canary
								</button>
							</div>

							{#if rolloutMode === 'canary'}
								<div class="max-h-40 space-y-1 overflow-y-auto rounded-[3px] border border-[#202938] bg-[#080a0e] p-2">
									{#each affectedNodes as n (n.id)}
										<label class="flex cursor-pointer items-center justify-between gap-2 rounded-[2px] px-1.5 py-1 font-mono text-xs hover:bg-[#132338]">
											<span class="flex items-center gap-2">
												<input
													type="checkbox"
													checked={canarySelected.includes(n.id)}
													onchange={() => toggleCanaryNode(n.id)}
													class="h-3.5 w-3.5 accent-[#5277c3]"
												/>
												<span class="text-[#eaf0f6]">{n.hostname}</span>
											</span>
											<span class="text-[10px] {n.status === 'online' ? 'text-[#38b27a]' : 'text-[#8392a5]'}">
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
					<div class="rounded-[3px] border border-[#59262c] bg-[#221114] px-3 py-2 text-xs text-[#df5a5a]">
						{execError}
					</div>
				{/if}
			</div>

			<div class="flex flex-wrap items-center justify-end gap-2 border-t border-[#202938] bg-[#0f131a] px-4 py-3">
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
