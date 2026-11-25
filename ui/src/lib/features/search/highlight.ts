// Paints search hits in rendered messages with the CSS Custom Highlight
// API (T-811): no DOM changes, so virtualized rows and text selection stay
// intact. Where the API is missing, navigation still works unpainted.
import { matchRanges } from './search.ts';

export const HIT = 'nt-search';
export const CURRENT = 'nt-search-current';

type Registry = { set(name: string, h: unknown): void; delete(name: string): void };
const registry = (): Registry | undefined =>
	typeof CSS !== 'undefined' && 'highlights' in CSS
		? (CSS as unknown as { highlights: Registry }).highlights
		: undefined;

/** Ranges of every hit inside `.body` elements of messages under `root`. */
export function hitRanges(
	root: ParentNode,
	terms: string[],
	currentId: string | null
): { hits: Range[]; current: Range[] } {
	const hits: Range[] = [];
	const current: Range[] = [];
	if (!terms.length) return { hits, current };
	for (const msg of root.querySelectorAll<HTMLElement>('[data-msg-id]')) {
		const into = msg.dataset.msgId === currentId ? current : hits;
		for (const body of msg.querySelectorAll('.body')) {
			const walker = document.createTreeWalker(body, NodeFilter.SHOW_TEXT);
			for (let n = walker.nextNode(); n; n = walker.nextNode()) {
				for (const [s, e] of matchRanges(n.textContent ?? '', terms)) {
					const r = document.createRange();
					r.setStart(n, s);
					r.setEnd(n, e);
					into.push(r);
				}
			}
		}
	}
	return { hits, current };
}

/** Replaces the painted hits; returns false without highlight support. */
export function paintHits(root: ParentNode, terms: string[], currentId: string | null): boolean {
	const reg = registry();
	if (!reg || typeof Highlight === 'undefined') return false;
	const { hits, current } = hitRanges(root, terms, currentId);
	reg.set(HIT, new Highlight(...hits));
	reg.set(CURRENT, new Highlight(...current));
	return true;
}

export function clearHits(): void {
	const reg = registry();
	reg?.delete(HIT);
	reg?.delete(CURRENT);
}
