<script lang="ts">
	interface Props {
		class?: string;
	}

	let { class: className = 'opacity-[0.045]' }: Props = $props();
</script>

<svg
	class="pointer-events-none absolute inset-0 h-full w-full {className}"
	aria-hidden="true"
>
	<defs>
		<pattern
			id="deskix-circuit"
			width="640"
			height="640"
			patternUnits="userSpaceOnUse"
		>
			<g fill="none" stroke="#edf1f5" stroke-width="1">
				<path d="M 0 96 H 144 L 184 136 H 336 V 264 H 464 L 504 224 H 640" />
				<path d="M 0 116 H 136 L 176 156 H 316 V 284 H 472 L 512 244 H 640" />
				<path d="M 72 0 V 184 L 116 228 V 416 H 256 L 296 376 H 432 V 512 H 640" />
				<path d="M 92 0 V 176 L 136 220 V 396 H 248 L 288 356 H 452 V 492 H 640" />
				<path d="M 232 0 V 72 L 272 112 H 520 V 344 L 560 384 H 640" />
				<path d="M 0 344 H 72 V 488 L 120 536 H 344 V 640" />
				<path d="M 0 584 H 192 V 448 H 376 V 584 H 512 L 552 544 V 640" />
				<path d="M 424 0 V 64 L 464 104 V 184 H 584 V 424 L 616 456 V 640" />
				<rect x="320" y="248" width="32" height="32" />
				<rect x="240" y="400" width="32" height="32" />
				<rect x="424" y="480" width="32" height="32" />
				<rect x="504" y="208" width="32" height="32" />
			</g>
			<g fill="#edf1f5">
				<rect x="142" y="94" width="4" height="4" />
				<rect x="334" y="134" width="4" height="4" />
				<rect x="334" y="262" width="4" height="4" />
				<rect x="462" y="262" width="4" height="4" />
				<rect x="114" y="414" width="4" height="4" />
				<rect x="254" y="414" width="4" height="4" />
				<rect x="430" y="374" width="4" height="4" />
				<rect x="430" y="510" width="4" height="4" />
				<rect x="518" y="110" width="4" height="4" />
				<rect x="518" y="342" width="4" height="4" />
				<rect x="190" y="446" width="4" height="4" />
				<rect x="374" y="446" width="4" height="4" />
				<rect x="374" y="582" width="4" height="4" />
				<rect x="582" y="182" width="4" height="4" />
				<rect x="582" y="422" width="4" height="4" />
				<rect x="70" y="342" width="4" height="4" />
				<rect x="70" y="486" width="4" height="4" />
				<rect x="342" y="534" width="4" height="4" />
			</g>
		</pattern>
	</defs>
	<rect width="100%" height="100%" fill="url(#deskix-circuit)" />
</svg>
