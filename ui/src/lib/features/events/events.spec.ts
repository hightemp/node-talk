import { describe, expect, it } from 'vitest';
import type { LogEvent } from '#lib/ipc/backend.ts';
import { EVENT_KINDS, exportFileName, kindLabel, matchesQuery } from './events.ts';

const ev = (o: Partial<LogEvent>): LogEvent => ({
	id: 1,
	ts: 0,
	level: 'info',
	kind: 'peer_lost',
	peer_id: null,
	text: null,
	...o
});

describe('event log helpers', () => {
	it('labels every core kind and passes unknown ones through', () => {
		// One per Rust EventKind (events.rs).
		expect(EVENT_KINDS).toHaveLength(23);
		expect(kindLabel('identity_conflict')).toBe('Identity used elsewhere');
		expect(kindLabel('share_denied')).toBe('Shared folder access refused');
		expect(kindLabel('file_failed')).toBe('File transfer failed');
		expect(kindLabel('something_new')).toBe('something_new');
	});

	it('matches text, kind label and peer name, case-insensitively', () => {
		const names = (id: string) => ({ p1: 'Алиса' })[id];
		const e = ev({ kind: 'file_failed', peer_id: 'p1', text: 'Disk full' });
		expect(matchesQuery(e, '', names)).toBe(true);
		expect(matchesQuery(e, 'disk', names)).toBe(true);
		expect(matchesQuery(e, 'transfer failed', names)).toBe(true);
		expect(matchesQuery(e, 'алис', names)).toBe(true);
		expect(matchesQuery(e, 'bob', names)).toBe(false);
	});

	it('names export files by date and format', () => {
		const at = new Date(2026, 10, 24, 9, 5);
		expect(exportFileName('csv', at)).toBe('nodetalk-events-2026-11-24.csv');
		expect(exportFileName('json', at)).toBe('nodetalk-events-2026-11-24.json');
	});
});
