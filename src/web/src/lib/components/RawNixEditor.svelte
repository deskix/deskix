<script lang="ts">
	import { tick } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';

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

<div class="space-y-4">
	{#if inheritedOrgCustomNix && inheritedOrgCustomNix.trim().length > 0}
		<Card.Root class="shadow-none">
			<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
				<Card.Title class="font-mono text-xs text-muted-foreground">
					org-custom.nix
				</Card.Title>
				<span class="border px-1.5 py-0.5 text-[10px] text-muted-foreground">
					read-only
				</span>
			</Card.Header>
			<Card.Content class="p-0">
				<pre class="max-h-48 overflow-auto bg-black p-3 font-mono text-xs text-muted-foreground">{inheritedOrgCustomNix}</pre>
			</Card.Content>
		</Card.Root>
	{/if}

	{#if inheritedCustomNix && inheritedCustomNix.trim().length > 0}
		<Card.Root class="shadow-none">
			<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
				<Card.Title class="font-mono text-xs text-muted-foreground">
					group-custom.nix
				</Card.Title>
				<span class="border px-1.5 py-0.5 text-[10px] text-muted-foreground">
					read-only
				</span>
			</Card.Header>
			<Card.Content class="p-0">
				<pre class="max-h-48 overflow-auto bg-black p-3 font-mono text-xs text-muted-foreground">{inheritedCustomNix}</pre>
			</Card.Content>
		</Card.Root>
	{/if}

	{#if onCustomNixChange !== undefined && customNix !== undefined}
		<Card.Root class="shadow-none">
			<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
				<Card.Title class="font-mono text-sm">{customTitle}</Card.Title>
				<span class="text-[11px] text-muted-foreground">{customLines} lines</span>
			</Card.Header>
			<Card.Content class="p-0">
				<textarea
					value={customNix}
					oninput={(e) => onCustomNixChange((e.currentTarget as HTMLTextAreaElement).value)}
					onkeydown={(e) => handleTab(e, onCustomNixChange)}
					spellcheck="false"
					rows="16"
					placeholder={PLACEHOLDER_CUSTOM}
					class="w-full resize-y bg-black p-3 font-mono text-xs leading-relaxed text-foreground placeholder:text-muted-foreground outline-none"
				></textarea>
			</Card.Content>
		</Card.Root>
	{/if}

	{#if onHardwareNixChange !== undefined && hardwareNix !== undefined}
		<Card.Root class="shadow-none">
			<Card.Header class="flex flex-row items-center justify-between border-b pb-3">
				<div class="flex items-center gap-3">
					<Card.Title class="font-mono text-sm">hardware.nix</Card.Title>
					<span class="text-[11px] text-muted-foreground">{hwLines} lines</span>
				</div>
				<Button
					variant="ghost"
					size="xs"
					onclick={() => onHardwareNixChange('')}
				>
					Clear
				</Button>
			</Card.Header>
			<Card.Content class="p-0">
				<textarea
					value={hardwareNix}
					oninput={(e) => onHardwareNixChange((e.currentTarget as HTMLTextAreaElement).value)}
					onkeydown={(e) => handleTab(e, onHardwareNixChange)}
					spellcheck="false"
					rows="10"
					placeholder={PLACEHOLDER_HARDWARE}
					class="w-full resize-y bg-black p-3 font-mono text-xs leading-relaxed text-foreground placeholder:text-muted-foreground outline-none"
				></textarea>
			</Card.Content>
		</Card.Root>
	{/if}
</div>
