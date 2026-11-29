// Virtualization math (T-706): a Fenwick tree over row heights gives
// O(log n) offsets and lookups, so 100k+ messages stay cheap.

export class HeightIndex {
	private heights: Float64Array;
	private tree: Float64Array;

	constructor(heights: ArrayLike<number>) {
		const n = heights.length;
		this.heights = Float64Array.from(heights);
		this.tree = new Float64Array(n + 1);
		// O(n) build.
		for (let i = 1; i <= n; i++) {
			this.tree[i] += this.heights[i - 1];
			const parent = i + (i & -i);
			if (parent <= n) this.tree[parent] += this.tree[i];
		}
	}

	get size(): number {
		return this.heights.length;
	}

	get total(): number {
		return this.offset(this.size);
	}

	height(i: number): number {
		return this.heights[i];
	}

	/** Sets row `i` to `h`; returns the change in total height. */
	set(i: number, h: number): number {
		const delta = h - this.heights[i];
		if (delta === 0) return 0;
		this.heights[i] = h;
		for (let j = i + 1; j <= this.size; j += j & -j) this.tree[j] += delta;
		return delta;
	}

	/** Sum of heights of rows `[0, i)`. */
	offset(i: number): number {
		let s = 0;
		for (let j = Math.min(i, this.size); j > 0; j -= j & -j) s += this.tree[j];
		return s;
	}

	/** Row containing vertical position `y` (clamped to valid rows). */
	indexAt(y: number): number {
		const n = this.size;
		if (n === 0 || y <= 0) return 0;
		let pos = 0;
		let rest = y;
		for (let step = 1 << Math.floor(Math.log2(n)); step > 0; step >>= 1) {
			const next = pos + step;
			if (next <= n && this.tree[next] <= rest) {
				pos = next;
				rest -= this.tree[next];
			}
		}
		return Math.min(pos, n - 1);
	}
}

export interface Range {
	start: number;
	/** Exclusive. */
	end: number;
}

/** Rows to render for a viewport at `scrollTop`, plus `overscan` each side. */
export function visibleRange(
	ix: HeightIndex,
	scrollTop: number,
	viewport: number,
	overscan: number
): Range {
	if (ix.size === 0) return { start: 0, end: 0 };
	const first = ix.indexAt(scrollTop);
	const last = ix.indexAt(scrollTop + viewport - 0.5);
	return {
		start: Math.max(0, first - overscan),
		end: Math.min(ix.size, last + 1 + overscan)
	};
}

export interface Anchor {
	index: number;
	/** Distance from the row top to the scroll position. */
	delta: number;
}

/** The row at the top of the viewport and how far into it we are. */
export function anchorAt(ix: HeightIndex, scrollTop: number): Anchor {
	const index = ix.indexAt(scrollTop);
	return { index, delta: scrollTop - ix.offset(index) };
}

/**
 * How many keys were added in front of the previous list (0 if not a
 * prepend). Measured on the last key: the first one can stay first, like a
 * day separator above older rows of the same day.
 */
export function prependedCount(prev: readonly string[], next: readonly string[]): number {
	if (!prev.length) return 0;
	const at = next.lastIndexOf(prev[prev.length - 1]);
	return Math.max(0, at - (prev.length - 1));
}

/**
 * The row to hold in place across a list change, scanning down from the
 * row at the top of the view (`index`): the first one still in the list
 * and, after a prepend, one that moved with it (T-1302: a separator that
 * stayed first used to pin the view to the top). `from`/`to` are its
 * positions before and after.
 */
export function anchorRow(
	prev: readonly string[],
	next: readonly string[],
	index: number,
	scan = 50
): { from: number; to: number } | null {
	const shift = prependedCount(prev, next);
	for (let i = index; i < Math.min(prev.length, index + scan); i++) {
		const to = next.indexOf(prev[i]);
		if (to >= 0 && (shift === 0 || to === i + shift)) return { from: i, to };
	}
	return null;
}

/** Rows actually on screen (no overscan) and whether the view is at the end. */
export interface VisibleState {
	start: number;
	/** Exclusive. */
	end: number;
	atBottom: boolean;
}

/** Imperative handle of `<VirtualList bind:this>`. */
export interface VirtualListApi {
	scrollToIndex(index: number, align?: 'start' | 'center' | 'end'): void;
	scrollToBottom(): void;
	atBottom(): boolean;
}
