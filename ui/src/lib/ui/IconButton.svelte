<script lang="ts">
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import Tooltip from './Tooltip.svelte';

	interface Props extends HTMLButtonAttributes {
		icon: IconName;
		/** Required: icon-only buttons need an accessible name (also the tooltip). */
		label: string;
		size?: 'sm' | 'md';
		pressed?: boolean;
		tone?: 'default' | 'danger';
		/** Show the label as a tooltip on hover/focus. */
		tooltip?: boolean;
	}

	let {
		icon,
		label,
		size = 'md',
		pressed,
		tone = 'default',
		tooltip = true,
		type = 'button',
		...rest
	}: Props = $props();

	/** A menu open from this button: its tooltip would sit on the menu. */
	const expanded = $derived(String(rest['aria-expanded']) === 'true');
</script>

{#snippet button(props: Record<string, unknown>)}
	<button
		{...props}
		{type}
		class="icon-btn {size} {tone}"
		aria-label={label}
		aria-pressed={pressed}
		{...rest}
	>
		<Icon name={icon} size={size === 'sm' ? 'sm' : 'md'} />
	</button>
{/snippet}

{#if tooltip}
	<Tooltip text={label} disabled={expanded}>
		{#snippet children(props: Record<string, unknown>)}{@render button(props)}{/snippet}
	</Tooltip>
{:else}
	{@render button({})}
{/if}

<style>
	.icon-btn {
		display: inline-grid;
		place-items: center;
		inline-size: var(--control-h);
		block-size: var(--control-h);
		padding: 0;
		border: none;
		border-radius: var(--radius-md);
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			background var(--dur-fast) var(--ease-out),
			color var(--dur-fast) var(--ease-out);
	}
	.sm {
		inline-size: calc(var(--control-h) * 0.8);
		block-size: calc(var(--control-h) * 0.8);
	}
	.icon-btn:hover:not(:disabled),
	.icon-btn[aria-pressed='true'] {
		background: var(--surface-2);
		color: var(--text);
	}
	.danger:hover:not(:disabled) {
		color: var(--danger);
	}
	.icon-btn:disabled {
		opacity: 0.5;
		cursor: default;
	}
</style>
