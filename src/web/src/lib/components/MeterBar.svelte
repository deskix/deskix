<script lang="ts">
	interface Props {
		percent: number;
		warnAt?: number;
		dangerAt?: number;
		widthClass?: string;
		heightClass?: string;
	}

	let {
		percent,
		warnAt = 85,
		dangerAt = 95,
		widthClass = 'w-16',
		heightClass = 'h-[3px]'
	}: Props = $props();

	const clamped = $derived(Math.min(100, Math.max(0, percent || 0)));
	const fillColor = $derived(
		clamped >= dangerAt ? 'bg-[#e05858]' : clamped >= warnAt ? 'bg-[#e0a038]' : 'bg-[#7ebae4]'
	);
</script>

<div
	class="overflow-hidden rounded-[1px] bg-[#1b1f25] {widthClass} {heightClass}"
	role="meter"
	aria-valuenow={Math.round(clamped)}
	aria-valuemin={0}
	aria-valuemax={100}
>
	<div class="h-full rounded-[1px] {fillColor}" style="width: {clamped}%"></div>
</div>
