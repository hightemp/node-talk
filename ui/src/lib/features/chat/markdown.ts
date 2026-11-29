// Markdown subset for messages (T-908, FR-C9): bold, italic,
// strikethrough, inline code, code blocks, quotes, lists, links.
// `html: false` escapes every tag; images, headings and tables are off
// (remote images are never loaded); links only use safe schemes.
import MarkdownIt from 'markdown-it';

const md = new MarkdownIt({ html: false, linkify: true, breaks: true, typographer: false });
md.disable([
	'image',
	'heading',
	'lheading',
	'table',
	'hr',
	'reference',
	'html_block',
	'html_inline'
]);

const SAFE_LINK = /^(https?:|mailto:)/i;
// markdown-it already rejects javascript:/vbscript:/file:/data:; only
// web and mail links are wanted in a chat.
md.validateLink = (url: string) => SAFE_LINK.test(url.trim());

const esc = (s: string) => md.utils.escapeHtml(s);

md.renderer.rules.link_open = (tokens, i, options, _env, self) => {
	tokens[i].attrSet('rel', 'noopener noreferrer');
	return self.renderToken(tokens, i, options);
};

/** Language names we pass to the highlighter: a plain identifier only. */
export function codeLanguage(info: string): string {
	const lang = info.trim().split(/\s+/)[0]?.toLowerCase() ?? '';
	return /^[a-z0-9+#_-]{1,20}$/.test(lang) ? lang : '';
}

let copyLabel = 'Copy code';

md.renderer.rules.fence = (tokens, i) => {
	const t = tokens[i];
	const lang = codeLanguage(t.info);
	const attr = lang ? ` data-lang="${esc(lang)}"` : '';
	return (
		`<div class="md-code"><button type="button" class="md-copy" data-copy aria-label="${esc(copyLabel)}">` +
		`${esc(copyLabel)}</button><pre tabindex="0"><code${attr}>${esc(t.content.replace(/\n$/, ''))}</code></pre></div>`
	);
};
md.renderer.rules.code_block = md.renderer.rules.fence;

/** Safe HTML for a Markdown message body. */
export function renderMarkdown(
	src: string,
	labels: { copy: string } = { copy: 'Copy code' }
): string {
	copyLabel = labels.copy;
	return md.render(src).trim();
}
