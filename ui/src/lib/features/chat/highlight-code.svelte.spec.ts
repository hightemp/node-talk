import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown.ts';
import { highlightCode } from './highlight-code.ts';

describe('highlightCode', () => {
	it('highlights known languages once and leaves others alone', async () => {
		const root = document.createElement('div');
		root.innerHTML = renderMarkdown(
			'```rust\nfn main() { let x = "<b>"; }\n```\n\n```klingon\nqapla\n```'
		);
		await highlightCode(root);
		const [rust, other] = root.querySelectorAll('code');
		expect(rust.classList.contains('hljs')).toBe(true);
		expect(rust.querySelector('.hljs-keyword')?.textContent).toBe('fn');
		expect(rust.textContent).toBe('fn main() { let x = "<b>"; }');
		expect(rust.querySelector('b')).toBeNull();
		expect(other.classList.contains('hljs')).toBe(false);
		expect(other.dataset.hl).toBe('1');
		const before = rust.innerHTML;
		await highlightCode(root);
		expect(rust.innerHTML).toBe(before);
	});
});
