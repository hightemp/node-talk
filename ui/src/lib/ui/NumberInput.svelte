<script lang="ts">
	import { t } from '#lib/i18n/index.ts';
	import IconButton from './IconButton.svelte';
	import Field from './Field.svelte';
	import { clampStep } from './util.ts';
	import './field.css';

	interface Props {
		label: string;
		value: number;
		min?: number;
		max?: number;
		step?: number;
		hint?: string;
		disabled?: boolean;
		onchange?: (value: number) => void;
	}

	let {
		label,
		value = $bindable(),
		min = Number.MIN_SAFE_INTEGER,
		max = Number.MAX_SAFE_INTEGER,
		step = 1,
		hint,
		disabled = false,
		onchange
	}: Props = $props();
	const id = $props.id();
	// Follows `value`, but the user may type freely until commit.
	let draft = $derived(String(value));

	function commit(next: number) {
		const v = clampStep(next, min, max, step);
		draft = String(v);
		if (v !== value) {
			value = v;
			onchange?.(v);
		}
	}
</script>

<Field {id} {label} {hint}>
	<div class="number">
		<IconButton
			icon="back"
			label={t('common.decrease')}
			size="sm"
			{disabled}
			onclick={() => commit(value - step)}
		/>
		<input
			{id}
			class="control"
			inputmode="numeric"
			autocomplete="off"
			{disabled}
			bind:value={draft}
			onkeydown={(e) => {
				if (e.key === 'Enter') commit(Number(draft));
				if (e.key === 'ArrowUp') {
					e.preventDefault();
					commit(value + step);
				}
				if (e.key === 'ArrowDown') {
					e.preventDefault();
					commit(value - step);
				}
			}}
			onblur={() => commit(Number(draft))}
		/>
		<IconButton
			icon="forward"
			label={t('common.increase')}
			size="sm"
			{disabled}
			onclick={() => commit(value + step)}
		/>
	</div>
</Field>

<style>
	.number {
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}
	input {
		text-align: center;
		font-variant-numeric: tabular-nums;
	}
</style>
