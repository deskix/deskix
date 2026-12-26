<script lang="ts" module>
	import { type VariantProps, tv } from "tailwind-variants";
	import { cn, type WithElementRef } from "#lib/utils.js";
	import type { HTMLAnchorAttributes, HTMLButtonAttributes } from "svelte/elements";

	export const buttonVariants = tv({
		base: "focus-visible:border-ring focus-visible:ring-ring/60 aria-invalid:ring-destructive/30 aria-invalid:border-destructive rounded-[3px] border border-transparent bg-clip-padding font-sans text-xs font-medium focus-visible:ring-1 aria-invalid:ring-1 active:translate-y-px [&_svg:not([class*='size-'])]:size-3.5 group/button inline-flex shrink-0 items-center justify-center whitespace-nowrap transition-none outline-none select-none disabled:pointer-events-none disabled:opacity-40 [&_svg]:pointer-events-none [&_svg]:shrink-0 cursor-pointer",
		variants: {
			variant: {
				default: "bg-[#5277c3] text-[#f5f9fd] border-[#5277c3] hover:bg-[#5e83d1]",
				outline: "border-[#2c394d] bg-[#141923] text-[#eaf0f6] hover:border-[#405370] hover:bg-[#1a212e]",
				secondary: "border-[#2a4a73] bg-[#132338] text-[#7ebae4] hover:bg-[#182e4a]",
				ghost: "text-[#8392a5] hover:bg-[#1a212e] hover:text-[#eaf0f6]",
				destructive: "border-[#59262c] bg-[#221114] text-[#df5a5a] hover:border-[#df5a5a] hover:bg-[#2d161a]",
				link: "text-[#7ebae4] underline-offset-4 hover:underline",
			},
			size: {
				default: "h-8 gap-1.5 px-3",
				xs: "h-6 gap-1 rounded-[3px] px-2 text-[11px]",
				sm: "h-7 gap-1.5 rounded-[3px] px-2.5 text-xs",
				lg: "h-9 gap-1.5 px-4 text-xs",
				icon: "size-8",
				"icon-xs": "size-6 rounded-[3px]",
				"icon-sm": "size-7 rounded-[3px]",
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
