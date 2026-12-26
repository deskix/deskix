<script lang="ts">
	interface Props {
		values: number[];
		width?: number;
		height?: number;
		warnAt?: number;
		dangerAt?: number;
		max?: number;
		label?: string;
	}

	let {
		values,
		width = 72,
		height = 20,
		warnAt = 85,
		dangerAt = 95,
		max = 100,
		label
	}: Props = $props();

	const PAD = 2.5;

	const safeMax = $derived(max > 0 ? max : 100);
	const latest = $derived(values.length > 0 ? values[values.length - 1] : 0);
	const strokeColor = $derived(
		latest >= dangerAt ? '#df5a5a' : latest >= warnAt ? '#d99b38' : '#7ebae4'
	);

	function mapY(val: number): number {
		const clamped = Math.min(safeMax, Math.max(0, val || 0));
		const usableH = Math.max(1, height - PAD * 2);
		return PAD + usableH * (1 - clamped / safeMax);
	}

	const geometry = $derived.by(() => {
		if (values.length === 0) {
			return { points: '', lastX: 0, lastY: height / 2 };
		}
		if (values.length === 1) {
			const y = mapY(values[0]);
			return {
				points: `0,${y.toFixed(1)} ${width.toFixed(1)},${y.toFixed(1)}`,
				lastX: width - PAD,
				lastY: y
			};
		}
		const usableW = Math.max(1, width - PAD * 2);
		const step = usableW / (values.length - 1);
		const pts = values.map((v, i) => {
			const x = PAD + i * step;
			const y = mapY(v);
			return `${x.toFixed(1)},${y.toFixed(1)}`;
		});
		const lastX = PAD + (values.length - 1) * step;
		const lastY = mapY(values[values.length - 1]);
		return {
			points: pts.join(' '),
			lastX,
			lastY
		};
	});
</script>

<svg
	{width}
	{height}
	viewBox="0 0 {width} {height}"
	class="block shrink-0 overflow-visible"
	role="img"
	aria-label={label ? `${label} sparkline` : 'Telemetry sparkline'}
>
	<line
		x1="0"
		y1={height / 2}
		x2={width}
		y2={height / 2}
		stroke="#202938"
		stroke-width="1"
		stroke-dasharray={values.length === 0 ? '2 3' : undefined}
		opacity="0.7"
	/>
	{#if values.length > 0}
		<polyline
			points={geometry.points}
			fill="none"
			stroke={strokeColor}
			stroke-width="1.5"
			stroke-linejoin="round"
			stroke-linecap="round"
		/>
		<circle cx={geometry.lastX} cy={geometry.lastY} r="2" fill={strokeColor} />
	{/if}
</svg>
