<script lang="ts">
	import { Label, RadioGroup } from 'bits-ui';

	interface Option {
		value: string;
		label: string;
		description?: string;
	}

	interface Props {
		label: string;
		options: Option[];
		value?: string;
		orientation?: 'vertical' | 'horizontal';
		onchange?: (value: string) => void;
	}

	let {
		label,
		options,
		value = $bindable(''),
		orientation = 'vertical',
		onchange
	}: Props = $props();
	const id = $props.id();
</script>

<div role="group" aria-labelledby="{id}-legend" class="group">
	<span id="{id}-legend" class="legend">{label}</span>
	<RadioGroup.Root
		bind:value
		{orientation}
		class="options {orientation}"
		onValueChange={(v) => onchange?.(v)}
	>
		{#each options as option (option.value)}
			<div class="option">
				<RadioGroup.Item
					id="{id}-{option.value}"
					value={option.value}
					class="radio"
					aria-label={option.label}
				>
					{#snippet children({ checked })}
						{#if checked}<span class="dot"></span>{/if}
					{/snippet}
				</RadioGroup.Item>
				<Label.Root for="{id}-{option.value}" class="radio-label">
					{option.label}
					{#if option.description}<small>{option.description}</small>{/if}
				</Label.Root>
			</div>
		{/each}
	</RadioGroup.Root>
</div>

<style>
	.group {
		display: grid;
		gap: var(--space-2);
	}
	.legend {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
	}
	:global(.options) {
		display: grid;
		gap: var(--space-2);
	}
	:global(.options.horizontal) {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-4);
	}
	.option {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	:global(.radio) {
		display: grid;
		place-items: center;
		inline-size: calc(18px * var(--scale, 1));
		block-size: calc(18px * var(--scale, 1));
		padding: 0;
		border: 1.5px solid var(--border-strong);
		border-radius: var(--radius-full);
		background: var(--surface-1);
		cursor: pointer;
	}
	:global(.radio[data-state='checked']) {
		border-color: var(--accent);
	}
	.dot {
		inline-size: 50%;
		block-size: 50%;
		border-radius: var(--radius-full);
		background: var(--accent);
	}
	:global(.radio-label) {
		display: grid;
		cursor: pointer;
	}
	small {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
</style>
