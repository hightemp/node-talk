import { describe, expect, it } from 'vitest';
import { codeLanguage, renderMarkdown } from './markdown.ts';

const html = (src: string) => renderMarkdown(src);

describe('renderMarkdown', () => {
	it('renders the FR-C9 subset', () => {
		expect(html('**b** *i* ~~s~~ `c`')).toBe(
			'<p><strong>b</strong> <em>i</em> <s>s</s> <code>c</code></p>'
		);
		expect(html('> quote')).toBe('<blockquote>\n<p>quote</p>\n</blockquote>');
		expect(html('- a\n- b')).toBe('<ul>\n<li>a</li>\n<li>b</li>\n</ul>');
		expect(html('line 1\nline 2')).toBe('<p>line 1<br>\nline 2</p>');
		expect(html('see https://example.org/x')).toBe(
			'<p>see <a href="https://example.org/x" rel="noopener noreferrer">https://example.org/x</a></p>'
		);
	});

	it('leaves out headings, tables and images', () => {
		expect(html('# Title')).toBe('<p># Title</p>');
		expect(html('![cat](https://evil.example/cat.png)')).not.toContain('<img');
		expect(html('| a |\n| - |\n| b |')).not.toContain('<table');
	});

	it('renders code blocks with a copy button and a safe language', () => {
		const out = renderMarkdown('```rust\nfn main() {}\n```', { copy: 'Copy' });
		expect(out).toContain('<button type="button" class="md-copy" data-copy aria-label="Copy">');
		expect(out).toContain('<code data-lang="rust">fn main() {}</code>');
		// A wide block scrolls sideways: keyboard users must reach it (T-1301).
		expect(out).toContain('<pre tabindex="0">');
		expect(codeLanguage('js" onmouseover="alert(1)')).toBe('');
		expect(codeLanguage(' TypeScript extra')).toBe('typescript');
	});

	describe('XSS vectors', () => {
		const vectors = [
			'<script>alert(1)</script>',
			'<img src=x onerror=alert(1)>',
			'<a href="javascript:alert(1)">x</a>',
			'[x](javascript:alert(1))',
			'[x](JaVaScRiPt:alert(1))',
			'[x](  javascript:alert(1))',
			'[x](vbscript:msgbox(1))',
			'[x](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)',
			'[x](file:///etc/passwd)',
			'<javascript:alert(1)>',
			'javascript:alert(1)',
			'[x](https://a.example "t\\" onmouseover=\\"alert(1))',
			'```js" onmouseover="alert(1)\ncode\n```',
			'<svg onload=alert(1)>',
			'<iframe src="https://evil.example"></iframe>',
			'[x](<javascript:alert(1)>)'
		];

		it.each(vectors)('neutralizes %s', (src) => {
			const out = html(src);
			// Escaped text may mention anything; real tags must stay harmless.
			const tags = out.match(/<[^>]+>/g) ?? [];
			for (const tag of tags) {
				expect(tag).not.toMatch(/^<\/?(script|img|iframe|svg|object|embed|style)/i);
				expect(tag).not.toMatch(/\son\w+\s*=/i);
				expect(tag).not.toMatch(/href="\s*(javascript|vbscript|data|file):/i);
			}
		});
	});
});
