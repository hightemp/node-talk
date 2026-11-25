import { afterEach, describe, expect, it } from 'vitest';
import { CURRENT, HIT, clearHits, hitRanges, paintHits } from './highlight.ts';

function fixture(): HTMLElement {
	const root = document.createElement('div');
	root.innerHTML = `
		<div data-msg-id="a"><span class="body">hello <a>hello</a> world</span><time>hello</time></div>
		<div data-msg-id="b"><span class="body">say hello</span></div>`;
	document.body.append(root);
	return root;
}

describe('search highlights', () => {
	afterEach(() => {
		clearHits();
		document.body.innerHTML = '';
	});

	it('finds hits in message bodies only, splitting out the current one', () => {
		const root = fixture();
		const { hits, current } = hitRanges(root, ['hello'], 'b');
		expect(hits.map((r) => r.toString())).toEqual(['hello', 'hello']);
		expect(current.map((r) => r.toString())).toEqual(['hello']);
		expect(hitRanges(root, [], 'b').hits).toEqual([]);
	});

	it('registers named highlights and clears them', () => {
		const root = fixture();
		expect(paintHits(root, ['world'], null)).toBe(true);
		expect(CSS.highlights.get(HIT)?.size).toBe(1);
		expect(CSS.highlights.get(CURRENT)?.size).toBe(0);
		clearHits();
		expect(CSS.highlights.has(HIT)).toBe(false);
	});
});
