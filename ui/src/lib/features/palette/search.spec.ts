import { describe, expect, it } from 'vitest';
import { fuzzyScore, rank } from './search.ts';

describe('fuzzyScore', () => {
	it('matches subsequences case-insensitively and rejects the rest', () => {
		expect(fuzzyScore('set', 'Open settings')).not.toBeNull();
		expect(fuzzyScore('OPS', 'open settings')).not.toBeNull();
		expect(fuzzyScore('xyz', 'Open settings')).toBeNull();
		expect(fuzzyScore('', 'anything')).toBe(0);
		expect(fuzzyScore('ал', 'Алиса')).not.toBeNull();
	});

	it('prefers prefixes, word starts and contiguous runs', () => {
		const s = (q: string, t: string) => fuzzyScore(q, t)!;
		expect(s('ali', 'Alice')).toBeGreaterThan(s('ali', 'Natalie'));
		expect(s('ts', 'Toggle sound')).toBeGreaterThan(s('ts', 'Lists'));
		expect(s('dark', 'Switch to dark theme')).toBeGreaterThan(s('dark', 'Do a random kick'));
	});
});

describe('rank', () => {
	const items = [
		{ id: 'settings', title: 'Open settings', keywords: ['preferences'] },
		{ id: 'alice', title: 'Alice' },
		{ id: 'theme', title: 'Switch to dark theme' }
	];

	it('keeps the original order for an empty query', () => {
		expect(rank(items, '', 2).map((i) => i.id)).toEqual(['settings', 'alice']);
	});

	it('orders by score and searches keywords', () => {
		expect(rank(items, 'pref', 10).map((i) => i.id)).toEqual(['settings']);
		expect(rank(items, 'a', 10)[0].id).toBe('alice');
		expect(rank(items, 'qqq', 10)).toEqual([]);
	});
});
