<script lang="ts">
	import { Label, Select } from 'bits-ui';
	import { Icon } from '#lib/icons/index.ts';
	import './menu.css';

	interface Option {
		value: string;
		label: string;
		disabled?: boolean;
	}

	interface Props {
		label: string;
		options: Option[];
		value?: string;
		placeholder?: string;
		disabled?: boolean;
		onchange?: (value: string) => void;
		/** Keep the label for screen readers only (toolbars). */
		hideLabel?: boolean;
	}

	let {
		label,
		options,
		value = $bindable(''),
		placeholder = '',
		disabled = false,
		onchange,
		hideLabel = false
	}: Props = $props();
	const id = $props.id();
	const selected = $derived(options.find((o) => o.value === value)?.label ?? placeholder);
</script>

<div class="select-field">
	<Label.Root
		id="{id}-label"
		for="{id}-trigger"
		class={hideLabel ? 'select-label sr-only' : 'select-label'}
	>
		{label}
	</Label.Root>
	<Select.Root
		type="single"
		bind:value
		items={options}
		{disabled}
		onValueChange={(v: string) => onchange?.(v)}
	>
		<Select.Trigger id="{id}-trigger" class="select-trigger" aria-labelledby="{id}-label">
			<span>{selected}</span>
			<Icon name="expand" size="sm" />
		</Select.Trigger>
		<Select.Portal>
			<Select.Content class="floating" sideOffset={4} aria-labelledby="{id}-label">
				<Select.Viewport>
					{#each options as option (option.value)}
						<Select.Item
							value={option.value}
							label={option.label}
							disabled={option.disabled}
							class="floating-item"
						>
							{#snippet children({ selected: isSelected })}
								<span>{option.label}</span>
								{#if isSelected}<span class="shortcut">
										<Icon name="status-sent" size="sm" />
									</span>{/if}
							{/snippet}
						</Select.Item>
					{/each}
				</Select.Viewport>
			</Select.Content>
		</Select.Portal>
	</Select.Root>
</div>

<style>
	.select-field {
		display: grid;
		gap: var(--space-1);
	}
	:global(.select-label.sr-only) {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	:global(.select-label) {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
	}
	:global(.select-trigger) {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		inline-size: 100%;
		block-size: var(--control-h);
		padding-inline: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--surface-1);
		color: var(--text);
		font: inherit;
		cursor: pointer;
	}
	:global(.select-trigger:hover) {
		border-color: var(--border-strong);
	}
	:global(.select-trigger[data-disabled]) {
		opacity: 0.55;
	}
</style>
