<script lang="ts">
	// Inline notice for a problem the user can act on (T-814): not a toast
	// (it stays while the problem lasts) and not a dialog (nothing blocks).
	import type { Snippet } from 'svelte';
	import { Icon, type IconName } from '#lib/icons/index.ts';

	interface Props {
		kind?: 'info' | 'warning' | 'error';
		title: string;
		description?: string;
		icon?: IconName;
		actions?: Snippet;
	}

	let { kind = 'warning', title, description, icon, actions }: Props = $props();
	const ICONS = { info: 'info', warning: 'key-changed', error: 'status-failed' } as const;
</script>

<div class="banner {kind}" role={kind === 'info' ? 'status' : 'alert'}>
	<Icon name={icon ?? ICONS[kind]} size="sm" />
	<div class="text">
		<strong>{title}</strong>
		{#if description}<span class="desc">{description}</span>{/if}
		{#if actions}<div class="actions">{@render actions()}</div>{/if}
	</div>
</div>

<style>
	.banner {
		display: flex;
		align-items: flex-start;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--border);
		border-inline-start-width: 3px;
		border-radius: var(--radius-md);
		background: var(--surface-2);
		color: var(--text);
		font-size: var(--text-sm);
	}
	.banner > :global(svg) {
		flex: none;
		margin-block-start: 2px;
	}
	.warning {
		border-inline-start-color: var(--warning);
	}
	.warning > :global(svg) {
		color: var(--warning);
	}
	.error {
		border-inline-start-color: var(--danger);
	}
	.error > :global(svg) {
		color: var(--danger);
	}
	.info {
		border-inline-start-color: var(--accent);
	}
	.info > :global(svg) {
		color: var(--accent);
	}
	.text {
		display: grid;
		gap: 2px;
		min-inline-size: 0;
	}
	.desc {
		color: var(--text-muted);
		overflow-wrap: anywhere;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-block-start: var(--space-1);
	}
</style>
