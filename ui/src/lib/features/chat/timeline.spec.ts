import { describe, expect, it } from 'vitest';
import { makeMessage } from '#lib/ipc/mock.ts';
import {
	buildRows,
	dayLabel,
	formatTime,
	linkify,
	statusInfo,
	unreadVisible,
	type Row
} from './timeline.ts';

// 2025-01-15 12:00:00 local time.
const NOON = new Date(2025, 0, 15, 12, 0, 0).getTime() / 1000;
const m = (id: string, ts: number, over: Partial<Parameters<typeof makeMessage>[0]> = {}) =>
	makeMessage({ id, peer_id: 'p', ts, body: id, ...over });
const shape = (rows: Row[]) =>
	rows.map((r) =>
		r.kind === 'day'
			? `day:${r.label}`
			: `${r.message.id}${r.first ? '^' : ''}${r.last ? '$' : ''}`
	);

describe('buildRows', () => {
	it('inserts day separators and groups by author within 5 minutes', () => {
		const rows = buildRows(
			[
				m('a', NOON - 86400, { direction: 'incoming' }),
				m('b', NOON, { direction: 'incoming' }),
				m('c', NOON + 120, { direction: 'incoming' }),
				m('d', NOON + 120 + 301, { direction: 'incoming' }),
				m('e', NOON + 500),
				m('f', NOON + 510)
			],
			NOON + 600,
			'en'
		);
		expect(shape(rows)).toEqual([
			'day:Yesterday',
			'a^$',
			'day:Today',
			'b^',
			'c$',
			'd^$',
			'e^',
			'f$'
		]);
		expect(rows.every((r, i) => rows.findIndex((x) => x.key === r.key) === i)).toBe(true);
	});

	it('handles an empty chat', () => {
		expect(buildRows([], NOON, 'en')).toEqual([]);
	});
});

describe('formatting', () => {
	it('labels days relative to today', () => {
		expect(dayLabel(NOON, NOON, 'en')).toBe('Today');
		expect(dayLabel(NOON - 86400, NOON, 'en')).toBe('Yesterday');
		expect(dayLabel(NOON - 5 * 86400, NOON, 'en')).toBe('January 10');
		expect(dayLabel(NOON - 400 * 86400, NOON, 'en')).toBe('December 12, 2023');
	});

	it('formats times with the locale', () => {
		const t = new Date(2025, 0, 15, 9, 5).getTime() / 1000;
		expect(formatTime(t, 'ru')).toBe('9:05');
		expect(formatTime(t, 'en')).toMatch(/9:05/);
	});

	it('maps statuses to icons and labels', () => {
		expect(statusInfo('read')).toEqual({ icon: 'status-read', label: 'Read' });
		expect(statusInfo('queued')).toEqual({
			icon: 'status-pending',
			label: 'Waiting for the peer'
		});
		expect(statusInfo('failed').icon).toBe('status-failed');
	});
});

describe('linkify', () => {
	it('splits out http(s) links and trims trailing punctuation', () => {
		expect(linkify('see https://example.com/a?b=1, and http://x.io.')).toEqual([
			{ text: 'see ' },
			{ url: 'https://example.com/a?b=1', text: 'https://example.com/a?b=1' },
			{ text: ', and ' },
			{ url: 'http://x.io', text: 'http://x.io' },
			{ text: '.' }
		]);
		expect(linkify('(https://a.b/c)')).toEqual([
			{ text: '(' },
			{ url: 'https://a.b/c', text: 'https://a.b/c' },
			{ text: ')' }
		]);
		expect(linkify('https://en.wikipedia.org/wiki/Foo_(bar).')).toEqual([
			{
				url: 'https://en.wikipedia.org/wiki/Foo_(bar)',
				text: 'https://en.wikipedia.org/wiki/Foo_(bar)'
			},
			{ text: '.' }
		]);
		expect(linkify('no links, javascript:alert(1)')).toEqual([
			{ text: 'no links, javascript:alert(1)' }
		]);
	});
});

describe('unreadVisible', () => {
	it('returns visible incoming messages not yet read', () => {
		const rows = buildRows(
			[
				m('a', NOON, { direction: 'incoming', status: 'read' }),
				m('b', NOON + 1, { direction: 'incoming', status: 'delivered' }),
				m('c', NOON + 2, { status: 'sent' }),
				m('d', NOON + 3, { direction: 'incoming', status: 'delivered' })
			],
			NOON,
			'en'
		);
		expect(unreadVisible(rows, 0, rows.length)).toEqual(['b', 'd']);
		expect(unreadVisible(rows, 0, 3)).toEqual(['b']);
	});
});
