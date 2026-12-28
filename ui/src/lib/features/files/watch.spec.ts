import { describe, expect, it } from 'vitest';
import { makeTransfer } from '#lib/ipc/mock.ts';
import type { Transfer } from '#lib/ipc/bindings.ts';
import { watchLocalJob, watchTransfers } from './watch.ts';

describe('watchTransfers (T-1506 moves)', () => {
	it('resolves once every transfer ended, true only if all arrived', async () => {
		const known = new Map<string, Transfer>();
		const watch = watchTransfers((id) => known.get(id), 5);
		const both = watch(['a', 'b']);
		known.set('a', makeTransfer({ id: 'a', state: 'done' }));
		known.set('b', makeTransfer({ id: 'b', state: 'active' }));
		let settled = false;
		void both.then(() => (settled = true));
		await new Promise((r) => setTimeout(r, 30));
		expect(settled).toBe(false);
		known.set('b', makeTransfer({ id: 'b', state: 'done' }));
		await expect(both).resolves.toBe(true);

		known.set('c', makeTransfer({ id: 'c', state: 'cancelled' }));
		await expect(watch(['a', 'c'])).resolves.toBe(false);
		await expect(watch([])).resolves.toBe(true);
	});
});

describe('watchLocalJob (T-1510)', () => {
	it('resolves once the job ended, true only when done', async () => {
		const states = new Map<string, string>([['j', 'running']]);
		const wait = watchLocalJob((id) => states.get(id) as never, 5);
		const done = wait('j');
		states.set('j', 'done');
		expect(await done).toBe(true);
		states.set('k', 'failed');
		expect(await wait('k')).toBe(false);
	});
});
