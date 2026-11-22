<script lang="ts">
	import { Slider } from 'bits-ui';

	interface Props {
		label: string;
		value?: number;
		min?: number;
		max?: number;
		step?: number;
		format?: (value: number) => string;
		onchange?: (value: number) => void;
	}

	let {
		label,
		value = $bindable(0),
		min = 0,
		max = 100,
		step = 1,
		format = String,
		onchange
	}: Props = $props();
	const id = $props.id();
</script>

<div class="slider-field">
	<div class="head">
		<span id="{id}-label">{label}</span>
		<output>{format(value)}</output>
	</div>
	<Slider.Root
		type="single"
		bind:value
		{min}
		{max}
		{step}
		class="slider"
		onValueChange={(v: number) => onchange?.(v)}
	>
		<span class="rail"><Slider.Range class="range" /></span>
		<Slider.Thumb index={0} class="knob" aria-labelledby="{id}-label" />
	</Slider.Root>
</div>

<style>
	.slider-field {
		display: grid;
		gap: var(--space-2);
	}
	.head {
		display: flex;
		justify-content: space-between;
		font-size: var(--text-sm);
	}
	output {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	:global(.slider) {
		position: relative;
		display: flex;
		align-items: center;
		inline-size: 100%;
		block-size: 20px;
		touch-action: none;
	}
	.rail {
		position: relative;
		flex: 1;
		block-size: 4px;
		border-radius: var(--radius-full);
		background: var(--surface-3);
		overflow: hidden;
	}
	:global(.range) {
		position: absolute;
		block-size: 100%;
		background: var(--accent);
	}
	:global(.knob) {
		display: block;
		inline-size: 16px;
		block-size: 16px;
		border-radius: var(--radius-full);
		background: var(--surface-1);
		border: 2px solid var(--accent);
		cursor: grab;
	}
</style>
