<script lang="ts" generics="T">
	// Virtualized list (T-706): variable row heights measured with a
	// ResizeObserver, scroll anchoring (prepends and resizes above the
	// viewport never move what the reader sees) and a chat mode that
	// starts at, and sticks to, the bottom.
	import type { Snippet } from 'svelte';
	import { onMount, untrack } from 'svelte';
	import {
		HeightIndex,
		anchorAt,
		anchorRow,
		visibleRange,
		type VisibleState
	} from './virtual.ts';

	interface Props {
		items: T[];
		key: (item: T, index: number) => string;
		row: Snippet<[T, number]>;
		/** Height guess for rows not measured yet. */
		estimate?: number;
		overscan?: number;
		/** Chat mode: start at the bottom and follow new rows while there. */
		stickToBottom?: boolean;
		/** Distance from an edge (px) that triggers `onreach*`. */
		threshold?: number;
		label: string;
		onreachstart?: () => void;
		onreachend?: () => void;
		/** Called when the on-screen rows or the at-bottom state change. */
		onvisible?: (state: VisibleState) => void;
		class?: string;
	}

	let {
		items,
		key,
		row,
		estimate = 48,
		overscan = 8,
		stickToBottom = false,
		threshold = 300,
		label,
		onreachstart,
		onreachend,
		onvisible,
		class: cls = ''
	}: Props = $props();

	const BOTTOM = Number.POSITIVE_INFINITY;
	/** Measured heights survive list changes, keyed by row key. */
	// eslint-disable-next-line svelte/prefer-svelte-reactivity -- plain cache; `rev` drives updates
	const heights = new Map<string, number>();
	let keys = $state.raw<string[]>([]);
	let keyIndex = new Map<string, number>();
	let ix = new HeightIndex([]);
	let rev = $state(0);
	let el = $state<HTMLDivElement>();
	let scrollTop = $state(0);
	let viewportH = $state(0);
	let stuck = untrack(() => stickToBottom);
	let pending: number | null = null;
	let startFired = false;
	let endFired = false;

	const following = () => stickToBottom && stuck;

	function rebuild(list: T[]): void {
		const next = list.map((item, i) => key(item, i));
		let target: number | null = null;
		let anchor: { at: number; delta: number } | null = null;
		if (following() || (!el && stickToBottom)) target = BOTTOM;
		else if (el && keys.length) {
			// Keep the row at the top of the view where it is (or the first
			// one below it that moved with a prepend).
			const a = anchorAt(ix, Math.max(0, el.scrollTop - pad));
			const row = anchorRow(keys, next, a.index);
			if (row)
				anchor = {
					at: row.to,
					delta: a.delta - (ix.offset(row.from) - ix.offset(a.index))
				};
		}
		if (next.length !== keys.length) {
			startFired = false;
			endFired = false;
		}
		ix = build(next);
		keys = next;
		keyIndex = new Map(next.map((k, i) => [k, i]));
		if (anchor) target = ix.offset(anchor.at) + anchor.delta;
		pending = target;
		rev++;
	}

	function build(next: string[]): HeightIndex {
		return new HeightIndex(next.map((k) => heights.get(k) ?? estimate));
	}

	$effect.pre(() => {
		const list = items;
		untrack(() => rebuild(list));
	});

	// After the DOM reflects the new heights, restore the scroll position.
	$effect(() => {
		void rev;
		untrack(applyPending);
	});

	function applyPending(): void {
		if (!el || pending === null) return;
		const y = pending === BOTTOM ? el.scrollHeight : pending + pad;
		pending = null;
		if (Math.abs(el.scrollTop - y) >= 0.5) el.scrollTop = y;
		scrollTop = el.scrollTop;
	}

	const total = $derived.by(() => {
		void rev;
		return ix.total;
	});
	const pad = $derived(stickToBottom ? Math.max(0, viewportH - total) : 0);
	const range = $derived.by(() => {
		void rev;
		return visibleRange(ix, Math.max(0, scrollTop - pad), viewportH || 800, overscan);
	});
	const top = $derived.by(() => {
		void rev;
		return pad + ix.offset(range.start);
	});

	let lastVisible = '';
	$effect(() => {
		void rev;
		const y = Math.max(0, scrollTop - pad);
		const h = viewportH;
		untrack(() => {
			if (!onvisible || !el || !h) return;
			const start = ix.size ? ix.indexAt(y) : 0;
			const end = ix.size ? Math.min(ix.size, ix.indexAt(y + h - 0.5) + 1) : 0;
			// From the model, not the DOM: reading scrollHeight here forced a
			// layout on every scroll frame (T-1302).
			const state = { start, end, atBottom: ix.total - y - h <= 4 };
			const sig = `${start}:${end}:${state.atBottom}`;
			if (sig === lastVisible) return;
			lastVisible = sig;
			onvisible(state);
		});
	});

	let observer: ResizeObserver | undefined;

	function onResize(entries: ResizeObserverEntry[]): void {
		if (!el) return;
		const anchor = anchorAt(ix, Math.max(0, el.scrollTop - pad));
		let changed = false;
		for (const entry of entries) {
			const node = entry.target as HTMLElement;
			if (node === el) {
				viewportH = el.clientHeight;
				changed = true;
				continue;
			}
			const k = node.dataset.key;
			const i = k === undefined ? undefined : keyIndex.get(k);
			if (k === undefined || i === undefined) continue;
			const h = entry.borderBoxSize?.[0]?.blockSize ?? node.offsetHeight;
			heights.set(k, h);
			if (ix.set(i, h) !== 0) changed = true;
		}
		if (!changed) return;
		pending = following() ? BOTTOM : ix.offset(anchor.index) + anchor.delta;
		rev++;
	}

	function measure(node: HTMLElement) {
		observer?.observe(node);
		return { destroy: () => observer?.unobserve(node) };
	}

	onMount(() => {
		observer = new ResizeObserver(onResize);
		if (el) {
			viewportH = el.clientHeight;
			observer.observe(el);
		}
		for (const node of el?.querySelectorAll<HTMLElement>('[data-key]') ?? [])
			observer.observe(node);
		return () => observer?.disconnect();
	});

	function onscroll(): void {
		if (!el) return;
		scrollTop = el.scrollTop;
		const fromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
		stuck = fromBottom <= 4;
		if (onreachstart && !startFired && el.scrollTop < threshold && !following()) {
			startFired = true;
			onreachstart();
		}
		if (
			onreachend &&
			!endFired &&
			fromBottom < threshold &&
			el.scrollHeight > el.clientHeight
		) {
			endFired = true;
			onreachend();
		}
	}

	/** Scrolls so that row `index` is at the start, center or end of the view. */
	export function scrollToIndex(index: number, align: 'start' | 'center' | 'end' = 'start') {
		if (!el || !ix.size) return;
		const i = Math.max(0, Math.min(ix.size - 1, index));
		const h = ix.height(i);
		const y =
			align === 'start'
				? ix.offset(i)
				: align === 'end'
					? ix.offset(i) + h - el.clientHeight
					: ix.offset(i) + h / 2 - el.clientHeight / 2;
		pending = Math.max(0, y);
		stuck = false;
		applyPending();
		onscroll();
	}

	export function scrollToBottom(): void {
		pending = BOTTOM;
		stuck = true;
		applyPending();
	}

	/** Whether the view is at the bottom (chat "jump to latest" hides). */
	export function atBottom(): boolean {
		if (!el) return true;
		return el.scrollHeight - el.scrollTop - el.clientHeight <= 4;
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div bind:this={el} class="virtual {cls}" role="list" aria-label={label} tabindex="0" {onscroll}>
	<div class="spacer" style:block-size="{pad + total}px">
		<div class="window" style:transform="translateY({top}px)">
			{#each items.slice(range.start, range.end) as item, j (keys[range.start + j])}
				<div
					role="listitem"
					data-key={keys[range.start + j]}
					aria-posinset={range.start + j + 1}
					aria-setsize={items.length}
					use:measure
				>
					{@render row(item, range.start + j)}
				</div>
			{/each}
		</div>
	</div>
</div>

<style>
	.virtual {
		flex: 1;
		min-block-size: 0;
		overflow-y: auto;
		overflow-anchor: none;
		overscroll-behavior: contain;
		outline: none;
	}
	.virtual:focus-visible {
		box-shadow: inset 0 0 0 2px var(--focus-ring);
	}
	.spacer {
		position: relative;
		contain: layout;
	}
	.window {
		position: absolute;
		inset-inline: 0;
		inset-block-start: 0;
	}
</style>
