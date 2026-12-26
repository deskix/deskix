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

<div class="divide-y divide-[#22262d]">
	{#if inheritedOrgCustomNix && inheritedOrgCustomNix.trim().length > 0}
		<section>
			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-5 py-2">
				<span class="font-mono text-xs font-medium text-[#9ab6dc]">org-custom.nix</span>
				<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#253c5e] bg-[#0e1724] px-2 py-0.5 text-[10px] text-[#9ab6dc]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#4f80d8]"></span>
					Org read-only
				</span>
			</div>
			<pre class="max-h-52 overflow-auto bg-[#060708] p-5 font-mono text-xs leading-relaxed text-[#7d8794]">{inheritedOrgCustomNix}</pre>
		</section>
	{/if}

	{#if inheritedCustomNix && inheritedCustomNix.trim().length > 0}
		<section>
			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-5 py-2">
				<span class="font-mono text-xs font-medium text-[#8fc4e8]">group-custom.nix</span>
				<span class="inline-flex items-center gap-1.5 rounded-[2px] border border-[#26466d] bg-[#101b29] px-2 py-0.5 text-[10px] text-[#8fc4e8]">
					<span class="h-1.5 w-1.5 rounded-full bg-[#7ebae4]"></span>
					Group read-only
				</span>
			</div>
			<pre class="max-h-52 overflow-auto bg-[#060708] p-5 font-mono text-xs leading-relaxed text-[#7d8794]">{inheritedCustomNix}</pre>
		</section>
	{/if}

	{#if onCustomNixChange !== undefined && customNix !== undefined}
		<section>
			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-5 py-2">
				<span class="font-mono text-xs font-medium text-[#edf1f5]">{customTitle}</span>
				<span class="font-mono text-[11px] text-[#7d8794]">{customLines} lines</span>
			</div>
			<textarea
				value={customNix}
				oninput={(e) => onCustomNixChange((e.currentTarget as HTMLTextAreaElement).value)}
				onkeydown={(e) => handleTab(e, onCustomNixChange)}
				spellcheck="false"
				rows="16"
				placeholder={PLACEHOLDER_CUSTOM}
				class="block w-full resize-y bg-[#060708] p-5 font-mono text-xs leading-relaxed text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:ring-1 focus:ring-inset focus:ring-[#7ebae4]/40"
			></textarea>
		</section>
	{/if}

	{#if onHardwareNixChange !== undefined && hardwareNix !== undefined}
		<section>
			<div class="flex items-center justify-between border-b border-[#22262d] bg-[#101215] px-5 py-2">
				<div class="flex items-baseline gap-2.5">
					<span class="font-mono text-xs font-medium text-[#edf1f5]">hardware.nix</span>
					<span class="font-mono text-[11px] text-[#7d8794]">{hwLines} lines</span>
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
				class="block w-full resize-y bg-[#060708] p-5 font-mono text-xs leading-relaxed text-[#edf1f5] outline-none placeholder:text-[#515a66] focus:ring-1 focus:ring-inset focus:ring-[#7ebae4]/40"
			></textarea>
		</section>
	{/if}
</div>
