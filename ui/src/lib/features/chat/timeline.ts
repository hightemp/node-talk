// Chat timeline logic (T-802): rows with day separators and author
// groups, time/status formatting, link detection. Pure and tested.
import { t } from '#lib/i18n/index.ts';
import { dateTimeFormat as formatter } from '#lib/i18n/format.ts';
import type { IconName } from '#lib/icons/index.ts';
import type { Message } from '#lib/ipc/backend.ts';

/** Bubbles (default) or an IRC-like list (Settings → Chat). */
export type MessageStyle = 'bubbles' | 'list';

/** Messages closer than this from the same author form one group. */
export const GROUP_GAP_SECS = 5 * 60;

export type Row =
	| { kind: 'day'; key: string; label: string }
	| { kind: 'msg'; key: string; message: Message; first: boolean; last: boolean };

const dayKey = (ts: number) => {
	const d = new Date(ts * 1000);
	return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
};

const startOfDay = (ts: number) => {
	const d = new Date(ts * 1000);
	return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 1000;
};

export function dayLabel(ts: number, nowSec: number, locale: string): string {
	const days = Math.round((startOfDay(nowSec) - startOfDay(ts)) / 86400);
	if (days === 0) return t('chat.today');
	if (days === 1) return t('chat.yesterday');
	const sameYear = new Date(ts * 1000).getFullYear() === new Date(nowSec * 1000).getFullYear();
	return formatter(locale, {
		day: 'numeric',
		month: 'long',
		year: sameYear ? undefined : 'numeric'
	}).format(new Date(ts * 1000));
}

export function formatTime(ts: number, locale: string): string {
	return formatter(locale, { hour: 'numeric', minute: '2-digit' }).format(new Date(ts * 1000));
}

export function buildRows(messages: Message[], nowSec: number, locale: string): Row[] {
	const rows: Row[] = [];
	let prev: Message | null = null;
	let prevRow: Extract<Row, { kind: 'msg' }> | null = null;
	for (const message of messages) {
		const newDay = !prev || dayKey(prev.ts) !== dayKey(message.ts);
		if (newDay) {
			rows.push({
				kind: 'day',
				key: `day:${dayKey(message.ts)}`,
				label: dayLabel(message.ts, nowSec, locale)
			});
		}
		const grouped =
			!newDay &&
			prev !== null &&
			prev.direction === message.direction &&
			message.ts - prev.ts <= GROUP_GAP_SECS;
		if (prevRow && !grouped) prevRow.last = true;
		const row = {
			kind: 'msg' as const,
			key: message.id,
			message,
			first: !grouped,
			last: false
		};
		rows.push(row);
		prev = message;
		prevRow = row;
	}
	if (prevRow) prevRow.last = true;
	return rows;
}

const STATUS: Record<Message['status'], { icon: IconName; key: Parameters<typeof t>[0] }> = {
	queued: { icon: 'status-pending', key: 'chat.status_queued' },
	sending: { icon: 'status-pending', key: 'chat.status_sending' },
	sent: { icon: 'status-sent', key: 'chat.status_sent' },
	delivered: { icon: 'status-delivered', key: 'chat.status_delivered' },
	read: { icon: 'status-read', key: 'chat.status_read' },
	failed: { icon: 'status-failed', key: 'chat.status_failed' }
};

export function statusInfo(status: Message['status']): { icon: IconName; label: string } {
	const s = STATUS[status];
	return { icon: s.icon, label: t(s.key) };
}

export type Segment = { text: string } | { url: string; text: string };

const URL_RE = /\bhttps?:\/\/[^\s<>"']+/gi;
const TRAILING = /[.,;:!?'")\]}]+$/;

/** Splits text into plain parts and http(s) links (FR-C9: autolinks). */
export function linkify(text: string): Segment[] {
	const out: Segment[] = [];
	let last = 0;
	for (const match of text.matchAll(URL_RE)) {
		let url = match[0];
		const start = match.index;
		// Drop trailing punctuation, but keep a ")" that closes one in the URL
		// ("…/wiki/Foo_(bar)").
		const trail = TRAILING.exec(url)?.[0] ?? '';
		url = url.slice(0, url.length - trail.length);
		const count = (c: string) => url.split(c).length - 1;
		if (trail.startsWith(')') && count('(') > count(')')) url += ')';
		if (start > last) out.push({ text: text.slice(last, start) });
		out.push({ url, text: url });
		last = start + url.length;
	}
	if (last < text.length) out.push({ text: text.slice(last) });
	return out.length ? out : [{ text }];
}

/** Ids of incoming, not yet read messages among rows `[start, end)`. */
export function unreadVisible(rows: Row[], start: number, end: number): string[] {
	const ids: string[] = [];
	for (const r of rows.slice(start, end)) {
		if (r.kind === 'msg' && r.message.direction === 'incoming' && r.message.status !== 'read')
			ids.push(r.message.id);
	}
	return ids;
}
