import { describe, expect, it } from 'vitest';
import { makeTransfer } from '#lib/ipc/mock.ts';
import { fullAvailable, isPicture, paged, pictures, zoomed } from './viewer.ts';

describe('image viewer logic', () => {
	it('picks pictures of a chat in order', () => {
		const list = [
			makeTransfer({
				id: '2',
				peer_id: 'a',
				file_name: 'b.jpg',
				started_at: 2,
				state: 'done'
			}),
			makeTransfer({
				id: '1',
				peer_id: 'a',
				file_name: 'x.bin',
				has_thumb: true,
				started_at: 1
			}),
			makeTransfer({ id: '3', peer_id: 'a', file_name: 'c.pdf', state: 'done' }),
			makeTransfer({ id: '4', peer_id: 'a', file_name: 'd.png', state: 'failed' }),
			makeTransfer({ id: '5', peer_id: 'z', file_name: 'e.png', state: 'done' })
		];
		expect(pictures(list, 'a').map((t) => t.id)).toEqual(['1', '2']);
		expect(isPicture(list[2])).toBe(false);
	});

	it('knows when the full picture is there', () => {
		expect(
			fullAvailable(makeTransfer({ id: 'o', direction: 'outgoing', state: 'active' }))
		).toBe(true);
		expect(fullAvailable(makeTransfer({ id: 'i', state: 'active' }))).toBe(false);
		expect(fullAvailable(makeTransfer({ id: 'd', state: 'done' }))).toBe(true);
	});

	it('zooms and pages within bounds', () => {
		expect(zoomed(1, 1)).toBe(1.25);
		expect(zoomed(1, -1)).toBe(0.8);
		expect(zoomed(8, 1)).toBe(8);
		expect(zoomed(0.25, -1)).toBe(0.25);
		expect(paged(0, 3, -1)).toBe(0);
		expect(paged(1, 3, 1)).toBe(2);
		expect(paged(2, 3, 1)).toBe(2);
	});
});
