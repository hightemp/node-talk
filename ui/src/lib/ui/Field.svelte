<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		id: string;
		label: string;
		hideLabel?: boolean;
		hint?: string;
		error?: string;
		children: Snippet;
	}

	let { id, label, hideLabel = false, hint, error, children }: Props = $props();
</script>

<div class="field">
	<label for={id} class:visually-hidden={hideLabel}>{label}</label>
	{@render children()}
	{#if error}
		<p id="{id}-error" class="error">{error}</p>
	{:else if hint}
		<p id="{id}-hint" class="hint">{hint}</p>
	{/if}
</div>

<style>
	.field {
		display: grid;
		gap: var(--space-1);
	}
	label {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
		color: var(--text);
	}
	.hint,
	.error {
		margin: 0;
		font-size: var(--text-sm);
	}
	.hint {
		color: var(--text-muted);
	}
	.error {
		color: var(--danger);
	}
	.visually-hidden {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
</style>
