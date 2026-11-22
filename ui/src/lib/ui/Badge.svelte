<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		tone?: 'accent' | 'neutral' | 'danger';
		/** Accessible text when the visible content is just a number. */
		label?: string;
		children: Snippet;
	}

	let { tone = 'accent', label, children }: Props = $props();
</script>

<span class="badge {tone}" aria-label={label}>{@render children()}</span>

<style>
	.badge {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-inline-size: 1.6em;
		padding-inline: 0.45em;
		block-size: 1.6em;
		border-radius: var(--radius-full);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		font-variant-numeric: tabular-nums;
	}
	.accent {
		background: var(--accent);
		color: var(--accent-text);
	}
	.neutral {
		background: var(--surface-3);
		color: var(--text);
	}
	.danger {
		background: var(--danger);
		color: var(--bg);
	}
</style>
