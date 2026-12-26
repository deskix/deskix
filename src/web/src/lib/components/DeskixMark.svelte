<script lang="ts">
	interface Props {
		size?: number;
		class?: string;
	}

	let { size = 16, class: className = '' }: Props = $props();
</script>

<!-- Replace SVG paths with official Deskix logo mark -->
<svg
	width={size}
	height={size}
	viewBox="0 0 16 16"
	fill="none"
	class="shrink-0 {className}"
	aria-hidden="true"
>
	<path d="M1.5 5V1.5H5" stroke="currentColor" stroke-width="1.25" />
	<path d="M11 1.5H14.5V5" stroke="currentColor" stroke-width="1.25" />
	<path d="M14.5 11V14.5H11" stroke="currentColor" stroke-width="1.25" />
	<path d="M5 14.5H1.5V11" stroke="currentColor" stroke-width="1.25" />
</svg>
