<script lang="ts">
	interface Props {
		size?: number;
		class?: string;
	}

	let { size = 18, class: className = '' }: Props = $props();
</script>

<svg
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill="none"
	class="shrink-0 {className}"
	aria-hidden="true"
>
	<polygon fill="#edf1f5" points="4,4.5 6,2.5 9,7.7 9,9.8 11,11.1 11,12.9 9,14.2 9,16.3 6,21.5 4,19.5" />
	<polygon fill="#edf1f5" points="7.2,2 16,2 20,8.8 20,11.3 15.2,11.3 15.2,10.2 13.2,6.8 10,6.8" />
	<polygon fill="#7ebae4" points="15.2,12.7 20,12.7 20,15.2 16,22 7.2,22 10,17.2 13.2,17.2 15.2,13.8" />
</svg>
