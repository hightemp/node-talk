<script lang="ts">
	import { Checkbox, Label } from 'bits-ui';
	import { Icon } from '#lib/icons/index.ts';

	interface Props {
		label: string;
		checked?: boolean;
		disabled?: boolean;
		onchange?: (checked: boolean) => void;
		/** Keep the label for screen readers only (table rows). */
		hideLabel?: boolean;
	}

	let {
		label,
		checked = $bindable(false),
		disabled = false,
		onchange,
		hideLabel = false
	}: Props = $props();
	const id = $props.id();
</script>

<div class="row">
	<Checkbox.Root {id} bind:checked {disabled} class="box" onCheckedChange={(c) => onchange?.(c)}>
		{#snippet children({ checked: on })}
			{#if on}<Icon name="status-sent" size="sm" />{/if}
		{/snippet}
	</Checkbox.Root>
	<Label.Root for={id} class={hideLabel ? 'label sr-only' : 'label'}>{label}</Label.Root>
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	:global(.box) {
		display: grid;
		place-items: center;
		inline-size: calc(18px * var(--scale, 1));
		block-size: calc(18px * var(--scale, 1));
		padding: 0;
		border: 1.5px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--surface-1);
		color: var(--accent-text);
		cursor: pointer;
	}
	:global(.box[data-state='checked']) {
		background: var(--accent);
		border-color: var(--accent);
	}
	:global(.box[data-disabled]) {
		opacity: 0.5;
	}
	:global(.label) {
		cursor: pointer;
		user-select: none;
	}
	:global(.label.sr-only) {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
</style>
