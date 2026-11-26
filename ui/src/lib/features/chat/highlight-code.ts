// Lazily highlights `code[data-lang]` blocks inside rendered Markdown.

/** Highlights the blocks under `root` that are not done yet. */
export async function highlightCode(root: ParentNode): Promise<void> {
	const blocks = [...root.querySelectorAll<HTMLElement>('code[data-lang]:not([data-hl])')];
	if (!blocks.length) return;
	const { highlight } = await import('./code-highlight.ts');
	for (const el of blocks) {
		el.dataset.hl = '1';
		const html = highlight(el.textContent ?? '', el.dataset.lang ?? '');
		if (html !== null) {
			// highlight.js escapes the code; only its own spans are added.
			el.innerHTML = html;
			el.classList.add('hljs');
		}
	}
}
