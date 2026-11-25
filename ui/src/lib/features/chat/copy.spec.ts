import { describe, expect, it } from 'vitest';
import { makeMessage } from '#lib/ipc/mock.ts';
import { firstLink, plainText, stripMarkdown, transcript } from './copy.ts';

// 2026-03-04 09:05 and 23:59 local time.
const at = (h: number, m: number, day = 4) => new Date(2026, 2, day, h, m).getTime() / 1000;

describe('stripMarkdown', () => {
	it('removes inline markers and keeps the text', () => {
		expect(stripMarkdown('**bold** and *it* and _it_ and ~~gone~~ and `code`')).toBe(
			'bold and it and it and gone and code'
		);
		expect(stripMarkdown('see [the docs](https://x.org/a) now')).toBe(
			'see the docs (https://x.org/a) now'
		);
	});

	it('removes block markers line by line', () => {
		expect(stripMarkdown('> quoted\n> more\n- one\n* two\n1. three\n# Title')).toBe(
			'quoted\nmore\none\ntwo\n1. three\nTitle'
		);
		expect(stripMarkdown('```js\nconst a = 1 * 2;\n```')).toBe('const a = 1 * 2;');
	});

	it('leaves code untouched and plain text alone', () => {
		expect(stripMarkdown('`**not bold**`')).toBe('**not bold**');
		expect(stripMarkdown('2 * 3 * 4 = 24, snake_case_name')).toBe(
			'2 * 3 * 4 = 24, snake_case_name'
		);
		expect(stripMarkdown('```\n# not a heading\n```')).toBe('# not a heading');
	});
});

describe('transcript', () => {
	const name = (m: { direction: string }) => (m.direction === 'outgoing' ? 'Me' : 'Alice');

	it('writes one line per message as [HH:MM] Name: text', () => {
		const out = transcript(
			[
				makeMessage({
					peer_id: 'a',
					ts: at(9, 5),
					body: 'Hi **there**',
					direction: 'incoming'
				}),
				makeMessage({ peer_id: 'a', ts: at(9, 7), body: 'Hello', direction: 'outgoing' })
			],
			name
		);
		expect(out).toBe('[09:05] Alice: Hi there\n[09:07] Me: Hello');
	});

	it('adds the date when the messages span days, indents extra lines, skips deleted', () => {
		const out = transcript(
			[
				makeMessage({
					peer_id: 'a',
					ts: at(23, 59, 3),
					body: 'line 1\nline 2',
					direction: 'incoming'
				}),
				makeMessage({
					peer_id: 'a',
					ts: at(0, 1),
					body: 'gone',
					deleted_at: 1,
					direction: 'incoming'
				}),
				makeMessage({ peer_id: 'a', ts: at(0, 2), body: 'next day', direction: 'incoming' })
			],
			name
		);
		expect(out).toBe(
			'[2026-03-03 23:59] Alice: line 1\n    line 2\n[2026-03-04 00:02] Alice: next day'
		);
	});

	it('uses the given text instead of the body (partial selections)', () => {
		const m = makeMessage({
			id: 'x',
			peer_id: 'a',
			ts: at(9, 5),
			body: 'Hello world',
			direction: 'incoming'
		});
		expect(transcript([m], name, new Map([['x', 'world']]))).toBe('[09:05] Alice: world');
	});
});

describe('helpers', () => {
	it('plainText strips markdown; firstLink finds a URL', () => {
		expect(plainText(makeMessage({ peer_id: 'a', body: '_hi_' }))).toBe('hi');
		expect(firstLink('go to https://example.org/x, then')).toBe('https://example.org/x');
		expect(firstLink('no links')).toBeNull();
	});
});
