// Command palette search (T-711): subsequence matching that rewards
// prefixes, word starts and contiguous runs. Small and dependency-free.

const isBoundary = (text: string, i: number) => i === 0 || /[\s\-_./]/.test(text[i - 1]);

/** Higher is better; `null` when `query` is not a subsequence of `text`. */
export function fuzzyScore(query: string, text: string): number | null {
	const q = query.trim().toLocaleLowerCase();
	if (!q) return 0;
	const t = text.toLocaleLowerCase();
	let score = 0;
	let from = 0;
	let prev = -2;
	for (const ch of q) {
		// Prefer the next occurrence at a word start, else the next one.
		let at = -1;
		for (let i = t.indexOf(ch, from); i !== -1; i = t.indexOf(ch, i + 1)) {
			if (at === -1) at = i;
			if (isBoundary(t, i) || i === prev + 1) {
				at = i;
				break;
			}
		}
		if (at === -1) return null;
		score += 1;
		if (isBoundary(t, at)) score += 6;
		if (at === prev + 1) score += 5;
		prev = at;
		from = at + 1;
	}
	if (t.startsWith(q)) score += 12;
	else if (t.includes(q)) score += 2 * q.length;
	return score - t.length / 100;
}

export interface Searchable {
	title: string;
	keywords?: string[];
}

/** Matching items, best first (original order for an empty query). */
export function rank<T extends Searchable>(items: T[], query: string, limit: number): T[] {
	if (!query.trim()) return items.slice(0, limit);
	const scored: { item: T; score: number; i: number }[] = [];
	items.forEach((item, i) => {
		let best = fuzzyScore(query, item.title);
		for (const k of item.keywords ?? []) {
			const s = fuzzyScore(query, k);
			if (s !== null && (best === null || s * 0.8 > best)) best = s * 0.8;
		}
		if (best !== null) scored.push({ item, score: best, i });
	});
	scored.sort((a, b) => b.score - a.score || a.i - b.i);
	return scored.slice(0, limit).map((s) => s.item);
}
