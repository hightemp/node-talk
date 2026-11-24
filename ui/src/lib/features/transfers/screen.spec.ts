import { describe, expect, it } from 'vitest';
import { makeTransfer } from '#lib/ipc/mock.ts';
import { bulkActions, bulkTargets, filterTransfers, summarize } from './screen.ts';

const list = [
	makeTransfer({
		id: 'a',
		state: 'active',
		direction: 'incoming',
		file_name: 'Report.pdf',
		peer_id: 'p1'
	}),
	makeTransfer({
		id: 'b',
		state: 'paused',
		direction: 'outgoing',
		file_name: 'movie.mkv',
		peer_id: 'p2'
	}),
	makeTransfer({
		id: 'c',
		state: 'pending',
		direction: 'incoming',
		file_name: 'x.zip',
		peer_id: 'p1'
	}),
	makeTransfer({
		id: 'd',
		state: 'done',
		direction: 'outgoing',
		file_name: 'notes.txt',
		peer_id: 'p2'
	}),
	makeTransfer({
		id: 'e',
		state: 'failed',
		direction: 'incoming',
		file_name: 'big.iso',
		peer_id: 'p1'
	}),
	makeTransfer({
		id: 'f',
		state: 'cancelled',
		direction: 'outgoing',
		file_name: 'old.doc',
		peer_id: 'p2'
	})
];
const names: Record<string, string> = { p1: 'Alice', p2: 'Борис' };
const ids = (v: { id: string }[]) => v.map((t) => t.id);
const f = (o: Partial<Parameters<typeof filterTransfers>[1]>) =>
	ids(filterTransfers(list, { state: 'all', dir: 'all', query: '', ...o }, (id) => names[id]));

describe('filterTransfers', () => {
	it('filters by state group, direction and text (file or peer name)', () => {
		expect(f({})).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);
		expect(f({ state: 'active' })).toEqual(['a', 'b', 'c']);
		expect(f({ state: 'done' })).toEqual(['d']);
		expect(f({ state: 'failed' })).toEqual(['e', 'f']);
		expect(f({ dir: 'outgoing' })).toEqual(['b', 'd', 'f']);
		expect(f({ state: 'active', dir: 'incoming' })).toEqual(['a', 'c']);
		expect(f({ query: 'report' })).toEqual(['a']);
		expect(f({ query: 'бор' })).toEqual(['b', 'd', 'f']);
	});
});

describe('bulk actions', () => {
	it('offers what applies to at least one selected transfer', () => {
		expect(bulkActions([])).toEqual([]);
		expect(bulkActions(list)).toEqual(['pause', 'resume', 'cancel', 'clear']);
		expect(bulkActions([list[0]])).toEqual(['pause', 'cancel']);
		expect(bulkActions([list[3], list[4]])).toEqual(['clear']);
		// A pending offer can be cancelled but not paused.
		expect(bulkActions([list[2]])).toEqual(['cancel']);
	});

	it('applies each action only to the transfers it fits', () => {
		expect(ids(bulkTargets(list, 'pause'))).toEqual(['a']);
		expect(ids(bulkTargets(list, 'resume'))).toEqual(['b']);
		expect(ids(bulkTargets(list, 'cancel'))).toEqual(['a', 'b', 'c']);
		expect(ids(bulkTargets(list, 'clear'))).toEqual(['d', 'e', 'f']);
	});
});

describe('summarize', () => {
	it('counts running transfers and sums their progress', () => {
		const s = summarize([
			makeTransfer({ id: '1', state: 'active', file_size: 100, bytes_done: 50 }),
			makeTransfer({ id: '2', state: 'paused', file_size: 300, bytes_done: 50 }),
			makeTransfer({ id: '3', state: 'done', file_size: 999, bytes_done: 999 })
		]);
		expect(s).toEqual({ running: 2, finished: 1, done: 100, total: 400 });
	});
});
