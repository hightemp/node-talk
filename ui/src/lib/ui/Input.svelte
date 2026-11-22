<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';
	import Field from './Field.svelte';
	import './field.css';

	interface Props extends Omit<HTMLInputAttributes, 'value'> {
		label: string;
		hideLabel?: boolean;
		hint?: string;
		error?: string;
		value?: string;
	}

	let {
		label,
		hideLabel,
		hint,
		error,
		value = $bindable(''),
		type = 'text',
		...rest
	}: Props = $props();
	const id = $props.id();
	const described = $derived(error ? `${id}-error` : hint ? `${id}-hint` : undefined);
</script>

<Field {id} {label} {hideLabel} {hint} {error}>
	<input
		{id}
		{type}
		class="control"
		bind:value
		autocomplete="off"
		spellcheck="false"
		aria-invalid={error ? 'true' : undefined}
		aria-describedby={described}
		{...rest}
	/>
</Field>
