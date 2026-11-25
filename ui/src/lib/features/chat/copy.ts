// Copying chat text (T-816, FR-C15): Markdown markers stripped from the
// visible text, and a clean `[HH:MM] Name: text` transcript for
// selections that span messages or for multi-select.
import type { Message } from '#lib/ipc/backend.ts';
import { linkify } from './timeline.ts';

const FENCE = /^\s*```/;

function stripInline(line: string): string {
	// Code spans first, kept verbatim through placeholders.
	const codes: string[] = [];
	let s = line.replace(/`([^`]+)`/g, (_, c: string) => `\u0000${codes.push(c) - 1}\u0000`);
	s = s
		.replace(/!?\[([^\]]+)\]\(([^)\s]+)\)/g, '$1 ($2)')
		.replace(/(\*\*|__)(?=\S)(.+?)(?<=\S)\1/g, '$2')
		.replace(/~~(?=\S)(.+?)(?<=\S)~~/g, '$1')
		.replace(/(^|[^\w*])\*(?=\S)([^*]+?)(?<=\S)\*(?!\w)/g, '$1$2')
		.replace(/(^|[^\w])_(?=\S)([^_]+?)(?<=\S)_(?!\w)/g, '$1$2');
	// eslint-disable-next-line no-control-regex
	return s.replace(/\u0000(\d+)\u0000/g, (_, i: string) => codes[Number(i)]);
}

/** The visible text of a Markdown message: markers removed. */
export function stripMarkdown(src: string): string {
	const out: string[] = [];
	let inCode = false;
	for (const line of src.split('\n')) {
		if (FENCE.test(line)) {
			inCode = !inCode;
			continue;
		}
		if (inCode) {
			out.push(line);
			continue;
		}
		const block = line
			.replace(/^\s{0,3}>\s?/, '')
			.replace(/^\s{0,3}#{1,6}\s+/, '')
			.replace(/^(\s*)[-*+]\s+/, '$1');
		out.push(stripInline(block));
	}
	return out.join('\n');
}

export const plainText = (m: Pick<Message, 'body'>): string => stripMarkdown(m.body);

const pad = (n: number) => String(n).padStart(2, '0');
const hhmm = (d: Date) => `${pad(d.getHours())}:${pad(d.getMinutes())}`;
const ymd = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/**
 * One line per message, `[HH:MM] Name: text` (with the date when the
 * messages span several days). `parts` replaces a message's text, e.g.
 * with the selected part of it.
 */
export function transcript(
	messages: Message[],
	nameOf: (m: Message) => string,
	parts?: Map<string, string>
): string {
	const shown = messages.filter((m) => m.deleted_at === null);
	const days = new Set(shown.map((m) => ymd(new Date(m.ts * 1000))));
	return shown
		.map((m) => {
			const d = new Date(m.ts * 1000);
			const stamp = days.size > 1 ? `${ymd(d)} ${hhmm(d)}` : hhmm(d);
			const text = (parts?.get(m.id) ?? plainText(m)).replace(/\n/g, '\n    ');
			return `[${stamp}] ${nameOf(m)}: ${text}`;
		})
		.join('\n');
}

export function firstLink(text: string): string | null {
	for (const s of linkify(text)) if ('url' in s) return s.url;
	return null;
}
