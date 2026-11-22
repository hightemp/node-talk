<script lang="ts">
	// Scroll container (T-706): themed scrollbars (tokens.css) plus edge
	// shadows that show where there is more content.
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';

	interface Props {
		children: Snippet;
		label?: string;
		class?: string;
		style?: string;
	}

	let { children, label, class: cls = '', style }: Props = $props();

	let el = $state<HTMLDivElement>();
	let start = $state(false);
	let end = $state(false);

	function update(): void {
		if (!el) return;
		start = el.scrollTop > 1;
		end = el.scrollHeight - el.scrollTop - el.clientHeight > 1;
	}

	onMount(() => {
		update();
		const ro = new ResizeObserver(update);
		if (el) {
			ro.observe(el);
			for (const child of el.children) ro.observe(child);
		}
		return () => ro.disconnect();
	});
</script>

<div class="scroll-area {cls}" {style}>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		bind:this={el}
		class="scroller"
		role={label ? 'region' : undefined}
		aria-label={label}
		tabindex={label ? 0 : undefined}
		data-start={start ? '' : undefined}
		data-end={end ? '' : undefined}
		onscroll={update}
	>
		{@render children()}
	</div>
	<div class="shadow start" class:on={start} aria-hidden="true"></div>
	<div class="shadow end" class:on={end} aria-hidden="true"></div>
</div>

<style>
	.scroll-area {
		position: relative;
		display: flex;
		flex-direction: column;
		min-block-size: 0;
	}
	.scroller {
		flex: 1;
		min-block-size: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		outline: none;
	}
	.scroller:focus-visible {
		box-shadow: inset 0 0 0 2px var(--focus-ring);
	}
	.shadow {
		position: absolute;
		inset-inline: 0;
		block-size: 8px;
		pointer-events: none;
		opacity: 0;
		transition: opacity var(--dur-fast) var(--ease-out);
	}
	.shadow.on {
		opacity: 1;
	}
	.shadow.start {
		inset-block-start: 0;
		background: linear-gradient(to bottom, var(--shadow), transparent);
	}
	.shadow.end {
		inset-block-end: 0;
		background: linear-gradient(to top, var(--shadow), transparent);
	}
</style>
