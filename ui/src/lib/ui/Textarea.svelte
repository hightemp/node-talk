<script lang="ts">
	import type { HTMLTextareaAttributes } from 'svelte/elements';
	import Field from './Field.svelte';
	import './field.css';

	interface Props extends Omit<HTMLTextareaAttributes, 'value'> {
		label: string;
		hideLabel?: boolean;
		hint?: string;
		error?: string;
		value?: string;
		minRows?: number;
		/** Grows up to this many rows, then scrolls (FR: composer). */
		maxRows?: number;
		element?: HTMLTextAreaElement;
	}

	let {
		label,
		hideLabel,
		hint,
		error,
		value = $bindable(''),
		minRows = 1,
		maxRows = 8,
		element = $bindable(),
		spellcheck = false,
		...rest
	}: Props = $props();
	const id = $props.id();

	function fit() {
		if (!element) return;
		const style = getComputedStyle(element);
		const line = parseFloat(style.lineHeight) || 20;
		const chrome =
			parseFloat(style.paddingBlockStart) +
			parseFloat(style.paddingBlockEnd) +
			parseFloat(style.borderBlockStartWidth) +
			parseFloat(style.borderBlockEndWidth);
		element.style.blockSize = 'auto';
		const wanted =
			element.scrollHeight +
			parseFloat(style.borderBlockStartWidth) +
			parseFloat(style.borderBlockEndWidth);
		const max = line * maxRows + chrome;
		const min = line * minRows + chrome;
		element.style.blockSize = `${Math.min(max, Math.max(min, wanted))}px`;
		element.style.overflowY = wanted > max ? 'auto' : 'hidden';
	}

	$effect(() => {
		void value;
		fit();
	});
</script>

<Field {id} {label} {hideLabel} {hint} {error}>
	<textarea
		{id}
		bind:this={element}
		bind:value
		class="control"
		rows={minRows}
		{spellcheck}
		aria-invalid={error ? 'true' : undefined}
		aria-describedby={error ? `${id}-error` : hint ? `${id}-hint` : undefined}
		{...rest}></textarea>
</Field>

<style>
	textarea {
		resize: none;
		line-height: var(--leading);
	}
</style>
