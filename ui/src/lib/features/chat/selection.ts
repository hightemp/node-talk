// Which messages a DOM selection touches, and which part of each body
// (T-816). Only `.body` text counts: chrome is never part of a copy.

/** Selected text per message id, in document order. */
export function selectedParts(range: Range, root: ParentNode): Map<string, string> {
	const parts = new Map<string, string>();
	for (const msg of root.querySelectorAll<HTMLElement>('[data-msg-id]')) {
		const body = msg.querySelector('.body');
		if (!body || !range.intersectsNode(body)) continue;
		const r = document.createRange();
		r.selectNodeContents(body);
		if (range.compareBoundaryPoints(Range.START_TO_START, r) > 0)
			r.setStart(range.startContainer, range.startOffset);
		if (range.compareBoundaryPoints(Range.END_TO_END, r) < 0)
			r.setEnd(range.endContainer, range.endOffset);
		const text = r.toString();
		if (text) parts.set(msg.dataset.msgId ?? '', text);
	}
	return parts;
}

/** Ids from `from` to `to` (inclusive, either order) within `ids`. */
export function idRange(ids: string[], from: string, to: string): string[] {
	const a = ids.indexOf(from);
	const b = ids.indexOf(to);
	if (a === -1 || b === -1) return [to];
	return ids.slice(Math.min(a, b), Math.max(a, b) + 1);
}
