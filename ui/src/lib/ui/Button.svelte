<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import Spinner from './Spinner.svelte';

	interface Props extends HTMLButtonAttributes {
		variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
		size?: 'sm' | 'md';
		icon?: IconName;
		loading?: boolean;
		children?: Snippet;
	}

	let {
		variant = 'secondary',
		size = 'md',
		icon,
		loading = false,
		disabled = false,
		type = 'button',
		children,
		...rest
	}: Props = $props();
</script>

<button
	{type}
	class="btn {variant} {size}"
	disabled={disabled || loading}
	aria-busy={loading ? 'true' : undefined}
	{...rest}
>
	{#if loading}
		<Spinner size="sm" decorative />
	{:else if icon}
		<Icon name={icon} size="sm" />
	{/if}
	{#if children}<span class="label">{@render children()}</span>{/if}
</button>

<style>
	.btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		block-size: var(--control-h);
		padding-inline: var(--space-4);
		border: 1px solid transparent;
		border-radius: var(--radius-md);
		font: inherit;
		font-weight: var(--weight-medium);
		cursor: pointer;
		user-select: none;
		transition:
			background var(--dur-fast) var(--ease-out),
			border-color var(--dur-fast) var(--ease-out);
	}
	.sm {
		block-size: calc(var(--control-h) * 0.8);
		padding-inline: var(--space-3);
		font-size: var(--text-sm);
	}
	.primary {
		background: var(--accent);
		color: var(--accent-text);
	}
	.primary:hover:not(:disabled) {
		background: var(--accent-hover);
	}
	.secondary {
		background: var(--surface-2);
		color: var(--text);
		border-color: var(--border);
	}
	.secondary:hover:not(:disabled) {
		background: var(--surface-3);
	}
	.ghost {
		background: transparent;
		color: var(--text);
	}
	.ghost:hover:not(:disabled) {
		background: var(--surface-2);
	}
	.danger {
		background: transparent;
		color: var(--danger);
		border-color: var(--danger);
	}
	.danger:hover:not(:disabled) {
		background: var(--surface-2);
	}
	.btn:disabled {
		opacity: 0.55;
		cursor: default;
	}
	.label {
		white-space: nowrap;
	}
</style>
