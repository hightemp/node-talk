<script lang="ts">
	import { t } from '#lib/i18n/index.ts';
	import { clampWidth, type WidthRule } from './layout.ts';

	interface Props {
		width: number;
		rule: WidthRule;
		/** +1 when dragging towards inline-end grows the panel, -1 otherwise. */
		direction?: 1 | -1;
		oncommit: (width: number) => void;
	}

	let { width = $bindable(), rule, direction = 1, oncommit }: Props = $props();
	let start = 0;
	let origin = 0;

	function down(e: PointerEvent) {
		const rtl = getComputedStyle(e.currentTarget as Element).direction === 'rtl';
		start = e.clientX * (rtl ? -1 : 1);
		origin = width;
		(e.currentTarget as Element).setPointerCapture(e.pointerId);
	}

	function move(e: PointerEvent) {
		if (!(e.currentTarget as Element).hasPointerCapture(e.pointerId)) return;
		const rtl = getComputedStyle(e.currentTarget as Element).direction === 'rtl';
		width = clampWidth(origin + (e.clientX * (rtl ? -1 : 1) - start) * direction, rule);
	}

	function key(e: KeyboardEvent) {
		const step = e.shiftKey ? 40 : 10;
		if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
			e.preventDefault();
			width = clampWidth(width + (e.key === 'ArrowRight' ? step : -step) * direction, rule);
			oncommit(width);
		}
	}
</script>

<!-- A focusable separator is the ARIA window-splitter widget pattern. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
	class="splitter"
	role="separator"
	aria-orientation="vertical"
	aria-label={t('shell.resize')}
	aria-valuenow={width}
	aria-valuemin={rule.min}
	aria-valuemax={rule.max}
	tabindex="0"
	onpointerdown={down}
	onpointermove={move}
	onpointerup={() => oncommit(width)}
	onkeydown={key}
></div>

<style>
	.splitter {
		inline-size: 6px;
		margin-inline: -3px;
		cursor: col-resize;
		position: relative;
		z-index: 1;
		touch-action: none;
	}
	.splitter:hover,
	.splitter:focus-visible {
		background: var(--accent-soft);
		outline: none;
	}
</style>
