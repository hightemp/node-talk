// Search helpers (T-811): the same word split as the core (FTS5 prefix
// match per word, substring fallback), highlighting and result snippets.

const WORD = /[\p{L}\p{N}]+/gu;

/** Lower-cased unique words; the trimmed raw text when there are none. */
export function searchTerms(query: string): string[] {
	const words = [...new Set((query.match(WORD) ?? []).map((w) => w.toLowerCase()))];
	if (words.length) return words;
	const raw = query.trim().toLowerCase();
	return raw ? [raw] : [];
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** `[start, end)` of every hit, in order and without overlaps. */
export function matchRanges(text: string, terms: string[]): [number, number][] {
	if (!terms.length) return [];
	const words = terms.filter((t) => /^[\p{L}\p{N}]+$/u.test(t));
	const others = terms.filter((t) => !words.includes(t));
	const alts = [
		...(words.length ? [`(?<![\\p{L}\\p{N}])(?:${words.map(escape).join('|')})`] : []),
		...others.map(escape)
	];
	const re = new RegExp(alts.join('|'), 'giu');
	const out: [number, number][] = [];
	for (const m of text.matchAll(re)) {
		if (!m[0]) continue;
		out.push([m.index, m.index + m[0].length]);
	}
	return out;
}

export interface SnippetPart {
	text: string;
	hit: boolean;
}

/** Up to `radius` characters around the first hit, hits marked. */
export function snippet(text: string, terms: string[], radius = 60): SnippetPart[] {
	const flat = text.replace(/\s+/g, ' ').trim();
	const ranges = matchRanges(flat, terms);
	if (!ranges.length) {
		const cut = flat.length > radius * 2;
		return [{ text: cut ? `${flat.slice(0, radius * 2)}…` : flat, hit: false }];
	}
	const from = Math.max(0, ranges[0][0] - radius);
	const to = Math.min(flat.length, ranges[0][1] + radius);
	const parts: SnippetPart[] = [];
	let at = from;
	for (const [s, e] of ranges) {
		if (s < from || e > to) continue;
		if (s > at) parts.push({ text: flat.slice(at, s), hit: false });
		parts.push({ text: flat.slice(s, e), hit: true });
		at = e;
	}
	if (at < to) parts.push({ text: flat.slice(at, to), hit: false });
	if (from > 0) {
		if (parts[0].hit) parts.unshift({ text: '…', hit: false });
		else parts[0] = { ...parts[0], text: `…${parts[0].text}` };
	}
	if (to < flat.length) {
		const last = parts[parts.length - 1];
		if (last.hit) parts.push({ text: '…', hit: false });
		else parts[parts.length - 1] = { ...last, text: `${last.text}…` };
	}
	return parts;
}

/** Next index in `dir`, wrapping; `-1` for an empty list. */
export function stepIndex(i: number, n: number, dir: 1 | -1): number {
	if (n <= 0) return -1;
	return (((i + dir) % n) + n) % n;
}
