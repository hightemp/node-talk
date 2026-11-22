<script lang="ts">
	import { Label, Switch } from 'bits-ui';

	interface Props {
		label: string;
		description?: string;
		checked?: boolean;
		disabled?: boolean;
		onchange?: (checked: boolean) => void;
	}

	let {
		label,
		description,
		checked = $bindable(false),
		disabled = false,
		onchange
	}: Props = $props();
	const id = $props.id();
</script>

<div class="row">
	<div class="text">
		<Label.Root for={id} class="switch-label">{label}</Label.Root>
		{#if description}<p id="{id}-desc">{description}</p>{/if}
	</div>
	<Switch.Root
		{id}
		bind:checked
		{disabled}
		class="track"
		aria-describedby={description ? `${id}-desc` : undefined}
		onCheckedChange={(c) => onchange?.(c)}
	>
		<Switch.Thumb class="thumb" />
	</Switch.Root>
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
	}
	.text {
		display: grid;
		gap: 2px;
	}
	:global(.switch-label) {
		cursor: pointer;
		user-select: none;
	}
	p {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	:global(.track) {
		position: relative;
		flex: none;
		inline-size: calc(36px * var(--scale, 1));
		block-size: calc(20px * var(--scale, 1));
		padding: 2px;
		border: none;
		border-radius: var(--radius-full);
		background: var(--surface-3);
		cursor: pointer;
		transition: background var(--dur-fast) var(--ease-out);
	}
	:global(.track[data-state='checked']) {
		background: var(--accent);
	}
	:global(.track[data-disabled]) {
		opacity: 0.5;
	}
	:global(.thumb) {
		display: block;
		inline-size: calc(16px * var(--scale, 1));
		block-size: calc(16px * var(--scale, 1));
		border-radius: var(--radius-full);
		background: var(--surface-1);
		box-shadow: 0 1px 3px var(--shadow);
		transition: translate var(--dur-fast) var(--ease-out);
	}
	:global(.thumb[data-state='checked']) {
		translate: calc(16px * var(--scale, 1)) 0;
	}
	:global([dir='rtl'] .thumb[data-state='checked']) {
		translate: calc(-16px * var(--scale, 1)) 0;
	}
</style>
