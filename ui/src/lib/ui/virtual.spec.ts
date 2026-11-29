import { describe, expect, it } from 'vitest';
import { HeightIndex, anchorAt, anchorRow, prependedCount, visibleRange } from './virtual.ts';

describe('HeightIndex', () => {
	it('answers offsets, totals and lookups with variable heights', () => {
		const ix = new HeightIndex([10, 20, 30, 40]);
		expect(ix.size).toBe(4);
		expect(ix.total).toBe(100);
		expect([0, 1, 2, 3, 4].map((i) => ix.offset(i))).toEqual([0, 10, 30, 60, 100]);
		expect(ix.indexAt(0)).toBe(0);
		expect(ix.indexAt(9.9)).toBe(0);
		expect(ix.indexAt(10)).toBe(1);
		expect(ix.indexAt(59)).toBe(2);
		expect(ix.indexAt(60)).toBe(3);
		expect(ix.indexAt(1e9)).toBe(3);
		expect(ix.indexAt(-5)).toBe(0);
	});

	it('updates one height and reports the delta', () => {
		const ix = new HeightIndex([10, 10, 10]);
		expect(ix.set(1, 25)).toBe(15);
		expect(ix.height(1)).toBe(25);
		expect(ix.offset(2)).toBe(35);
		expect(ix.total).toBe(45);
		expect(ix.set(1, 25)).toBe(0);
	});

	it('is empty-safe', () => {
		const ix = new HeightIndex([]);
		expect(ix.total).toBe(0);
		expect(ix.indexAt(10)).toBe(0);
		expect(visibleRange(ix, 0, 500, 5)).toEqual({ start: 0, end: 0 });
	});

	it('builds and queries 100k rows fast (benchmark)', () => {
		const n = 100_000;
		const heights = Array.from({ length: n }, (_, i) => 40 + (i % 7) * 13);
		const t0 = performance.now();
		const ix = new HeightIndex(heights);
		let sum = 0;
		for (let q = 0; q < 20_000; q++) {
			const y = (q * 7919) % ix.total;
			const r = visibleRange(ix, y, 800, 8);
			sum += r.end - r.start;
			ix.set(q % n, 50 + (q % 5));
		}
		const ms = performance.now() - t0;
		expect(sum).toBeGreaterThan(0);
		expect(ms).toBeLessThan(250);
	});
});

describe('visibleRange', () => {
	const ix = new HeightIndex(Array.from({ length: 100 }, () => 50));

	it('covers the viewport plus overscan', () => {
		expect(visibleRange(ix, 0, 200, 0)).toEqual({ start: 0, end: 4 });
		expect(visibleRange(ix, 1000, 200, 0)).toEqual({ start: 20, end: 24 });
		expect(visibleRange(ix, 1010, 200, 2)).toEqual({ start: 18, end: 27 });
		expect(visibleRange(ix, 4900, 200, 3)).toEqual({ start: 95, end: 100 });
	});
});

describe('scroll anchoring', () => {
	it('finds how many keys were prepended', () => {
		expect(prependedCount(['c', 'd'], ['a', 'b', 'c', 'd', 'e'])).toBe(2);
		expect(prependedCount(['a', 'b'], ['a', 'b', 'c'])).toBe(0);
		expect(prependedCount([], ['a'])).toBe(0);
		expect(prependedCount(['x'], ['a', 'b'])).toBe(0);
		// A day separator stays first while older rows of that day come in.
		expect(prependedCount(['day', 'm1', 'm2'], ['day', 'm-1', 'm0', 'm1', 'm2'])).toBe(2);
		// Something appended at the same time does not matter.
		expect(prependedCount(['c', 'd'], ['a', 'c', 'd', 'e'])).toBe(1);
	});

	it('anchors on a row that moved with the prepend (T-1302)', () => {
		const prev = ['day', 'm1', 'm2', 'm3'];
		const next = ['day', 'm-1', 'm0', 'm1', 'm2', 'm3'];
		// The separator at the top did not move: the next row is the anchor.
		expect(anchorRow(prev, next, 0)).toEqual({ from: 1, to: 3 });
		expect(anchorRow(prev, next, 2)).toEqual({ from: 2, to: 4 });
		// No prepend: the row stays where it is (or wherever it went).
		expect(anchorRow(['a', 'b'], ['a', 'b', 'c'], 1)).toEqual({ from: 1, to: 1 });
		expect(anchorRow(['a', 'b', 'c'], ['a', 'c'], 1)).toEqual({ from: 2, to: 1 });
		expect(anchorRow(['a'], ['z'], 0)).toBeNull();
	});

	it('keeps the first visible row in place across a prepend', () => {
		const before = new HeightIndex([30, 30, 30, 30]);
		const anchor = anchorAt(before, 45); // inside row 1, 15 px down
		expect(anchor).toEqual({ index: 1, delta: 15 });
		const after = new HeightIndex([20, 40, 30, 30, 30, 30]); // two older rows
		expect(after.offset(anchor.index + 2) + anchor.delta).toBe(105);
	});
});
