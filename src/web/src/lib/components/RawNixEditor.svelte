<script lang="ts">
	import { tick } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';

	interface Props {
		customNix?: string;
		customTitle?: string;
		onCustomNixChange?: (next: string) => void;
		inheritedOrgCustomNix?: string;
		inheritedCustomNix?: string;
		hardwareNix?: string;
		onHardwareNixChange?: (next: string) => void;
	}

	let {
		customNix,
		customTitle = 'custom.nix',
		onCustomNixChange,
		inheritedOrgCustomNix,
		inheritedCustomNix,
		hardwareNix,
		onHardwareNixChange
	}: Props = $props();

	const PLACEHOLDER_CUSTOM = `{ ... }: {\n  # NixOS module override\n}\n`;
	const PLACEHOLDER_HARDWARE = `{ ... }: {\n  fileSystems."/" = { device = "/dev/null"; fsType = "ext4"; };\n  boot.loader.systemd-boot.enable = true;\n}\n`;

	const customLines = $derived(customNix ? customNix.split('\n').length : 1);
	const hwLines = $derived(hardwareNix ? hardwareNix.split('\n').length : 1);

	function handleTab(e: KeyboardEvent, setter: (val: string) => void) {
		if (e.key !== 'Tab') return;
		e.preventDefault();
		const el = e.currentTarget as HTMLTextAreaElement;
		const start = el.selectionStart;
		const end = el.selectionEnd;
		const next = el.value.slice(0, start) + '  ' + el.value.slice(end);
		setter(next);
		void tick().then(() => {
			el.selectionStart = el.selectionEnd = start + 2;
		});
	}
</script>

<div class="space-y-4 p-5">
	{#if inheritedOrgCustomNix && inheritedOrgCustomNix.trim().length > 0}
		<section class="overflow-hidden rounded-[4px] border border-[#2c4673] bg-[#141923]">
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-4 py-2">
				<span class="font-mono text-xs font-medium text-[#9eb5d9]">org-custom.nix</span>
				<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2c4673] bg-[#0e192b] px-2 py-0.5 text-[10px] text-[#9eb5d9]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#5277c3]"></span>
					Org read-only
				</span>
			</div>
			<pre class="max-h-52 overflow-auto bg-[#080a0e] p-4 font-mono text-xs leading-relaxed text-[#8392a5]">{inheritedOrgCustomNix}</pre>
		</section>
	{/if}

	{#if inheritedCustomNix && inheritedCustomNix.trim().length > 0}
		<section class="overflow-hidden rounded-[4px] border border-[#2a4a73] bg-[#141923]">
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-4 py-2">
				<span class="font-mono text-xs font-medium text-[#8fc4e8]">group-custom.nix</span>
				<span class="inline-flex items-center gap-1.5 rounded-[3px] border border-[#2a4a73] bg-[#0f1f33] px-2 py-0.5 text-[10px] text-[#8fc4e8]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					Group read-only
				</span>
			</div>
			<pre class="max-h-52 overflow-auto bg-[#080a0e] p-4 font-mono text-xs leading-relaxed text-[#8392a5]">{inheritedCustomNix}</pre>
		</section>
	{/if}

	{#if onCustomNixChange !== undefined && customNix !== undefined}
		<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-4 py-2">
				<span class="font-mono text-xs font-medium text-[#eaf0f6]">{customTitle}</span>
				<span class="font-mono text-[11px] text-[#8392a5]">{customLines} lines</span>
			</div>
			<textarea
				value={customNix}
				oninput={(e) => onCustomNixChange((e.currentTarget as HTMLTextAreaElement).value)}
				onkeydown={(e) => handleTab(e, onCustomNixChange)}
				spellcheck="false"
				rows="16"
				placeholder={PLACEHOLDER_CUSTOM}
				class="block w-full resize-y bg-[#080a0e] p-4 font-mono text-xs leading-relaxed text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:ring-1 focus:ring-inset focus:ring-[#7ebae4]/40"
			></textarea>
		</section>
	{/if}

	{#if onHardwareNixChange !== undefined && hardwareNix !== undefined}
		<section class="overflow-hidden rounded-[4px] border border-[#202938] bg-[#141923]">
			<div class="flex items-center justify-between border-b border-[#202938] bg-[#0f131a] px-4 py-2">
				<div class="flex items-baseline gap-2.5">
					<span class="font-mono text-xs font-medium text-[#eaf0f6]">hardware.nix</span>
					<span class="font-mono text-[11px] text-[#8392a5]">{hwLines} lines</span>
				</div>
				<Button variant="ghost" size="xs" onclick={() => onHardwareNixChange('')}>
					Clear
				</Button>
			</div>
			<textarea
				value={hardwareNix}
				oninput={(e) => onHardwareNixChange((e.currentTarget as HTMLTextAreaElement).value)}
				onkeydown={(e) => handleTab(e, onHardwareNixChange)}
				spellcheck="false"
				rows="12"
				placeholder={PLACEHOLDER_HARDWARE}
				class="block w-full resize-y bg-[#080a0e] p-4 font-mono text-xs leading-relaxed text-[#eaf0f6] outline-none placeholder:text-[#556477] focus:ring-1 focus:ring-inset focus:ring-[#7ebae4]/40"
			></textarea>
		</section>
	{/if}
</div>
