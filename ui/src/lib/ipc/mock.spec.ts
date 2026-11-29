import { describe, expect, it } from 'vitest';
import { bulkMessages } from './mock.ts';

describe('bulkMessages', () => {
	it('makes a long, deterministic, chronological history (T-1302)', () => {
		const a = bulkMessages('bob', 1000, 2_000_000_000);
		expect(a).toHaveLength(1000);
		expect(a.every((m) => m.peer_id === 'bob')).toBe(true);
		expect(a.map((m) => m.ts)).toEqual([...a.map((m) => m.ts)].sort((x, y) => x - y));
		expect(a.at(-1)!.ts).toBeLessThan(2_000_000_000);
		expect(new Set(a.map((m) => m.id)).size).toBe(1000);
		expect(bulkMessages('bob', 1000, 2_000_000_000).map((m) => m.body)).toEqual(
			a.map((m) => m.body)
		);
	});

	it('mixes directions, lengths and Markdown like a real chat', () => {
		const a = bulkMessages('bob', 200, 2_000_000_000);
		expect(new Set(a.map((m) => m.direction))).toEqual(new Set(['incoming', 'outgoing']));
		expect(a.some((m) => m.format === 'markdown')).toBe(true);
		expect(a.some((m) => m.body.length > 200)).toBe(true);
	});
});
