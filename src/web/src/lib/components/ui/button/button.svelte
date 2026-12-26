<script lang="ts" module>
	import { type VariantProps, tv } from "tailwind-variants";
	import { cn, type WithElementRef } from "#lib/utils.js";
	import type { HTMLAnchorAttributes, HTMLButtonAttributes } from "svelte/elements";

	export const buttonVariants = tv({
		base: "focus-visible:border-[#7ebae4] focus-visible:ring-[#7ebae4]/60 aria-invalid:ring-destructive/30 aria-invalid:border-destructive rounded-[2px] border border-transparent bg-clip-padding font-sans text-xs font-medium shadow-none focus-visible:ring-1 aria-invalid:ring-1 active:translate-y-px [&_svg:not([class*='size-'])]:size-3.5 group/button inline-flex shrink-0 items-center justify-center whitespace-nowrap transition-none outline-none select-none disabled:pointer-events-none disabled:opacity-40 [&_svg]:pointer-events-none [&_svg]:shrink-0 cursor-pointer",
		variants: {
			variant: {
				default: "bg-[#e8eef5] text-[#090a0c] border-[#e8eef5] font-medium hover:bg-[#ffffff] hover:border-[#ffffff]",
				outline: "border-[#323944] bg-[#15181c] text-[#edf1f5] hover:border-[#475160] hover:bg-[#1b1f25]",
				secondary: "border-[#26466d] bg-[#101b29] text-[#7ebae4] hover:bg-[#152438]",
				ghost: "text-[#7d8794] hover:bg-[#1b1f25] hover:text-[#edf1f5]",
				destructive: "border-[#522328] bg-[#15181c] text-[#e05858] hover:border-[#e05858] hover:bg-[#1f1012]",
				link: "text-[#7ebae4] underline-offset-4 hover:underline",
			},
			size: {
				default: "h-8 gap-1.5 px-3",
				xs: "h-6 gap-1 rounded-[2px] px-2 text-[11px]",
				sm: "h-7 gap-1.5 rounded-[2px] px-2.5 text-xs",
				lg: "h-9 gap-1.5 px-4 text-xs",
				icon: "size-8",
				"icon-xs": "size-6 rounded-[2px]",
				"icon-sm": "size-7 rounded-[2px]",
				"icon-lg": "size-9",
			},
		},
		defaultVariants: {
			variant: "default",
			size: "default",
		},
	});

	export type ButtonVariant = VariantProps<typeof buttonVariants>["variant"];
	export type ButtonSize = VariantProps<typeof buttonVariants>["size"];

	export type ButtonProps = WithElementRef<HTMLButtonAttributes> &
		WithElementRef<HTMLAnchorAttributes> & {
			variant?: ButtonVariant;
			size?: ButtonSize;
		};
</script>

<script lang="ts">
	let {
		class: className,
		variant = "default",
		size = "default",
		ref = $bindable(null),
		href = undefined,
		type = "button",
		disabled,
		children,
		...restProps
	}: ButtonProps = $props();
</script>

{#if href}
	<a
		bind:this={ref}
		data-slot="button"
		class={cn(buttonVariants({ variant, size }), className)}
		href={disabled ? undefined : href}
		aria-disabled={disabled}
		role={disabled ? "link" : undefined}
		tabindex={disabled ? -1 : undefined}
		{...restProps}
	>
		{@render children?.()}
	</a>
{:else}
	<button
		bind:this={ref}
		data-slot="button"
		class={cn(buttonVariants({ variant, size }), className)}
		{type}
		{disabled}
		{...restProps}
	>
		{@render children?.()}
	</button>
{/if}
