import { describe, expect, it, vi } from 'vitest';
import { makePeer, makeTransfer } from '#lib/ipc/mock.ts';
import type { TransfersStore } from '#lib/stores/index.svelte.ts';
import { toasts } from '#lib/ui/index.ts';
import { createFileActions } from './actions.ts';

describe('file actions', () => {
	it('warns that a 0.1.x receiver does not notice a cancel (T-1004)', async () => {
		const cancel = vi.fn(() => Promise.resolve());
		const store = { cancel } as unknown as TransfersStore;
		const v1 = makePeer({ id: 'a', nickname: 'alice' });
		const v2 = makePeer({ id: 'b', nickname: 'bob', proto_max: 2 });
		const peers: Record<string, typeof v1> = { a: v1, b: v2 };
		const run = createFileActions(store, {}, (id) => peers[id]);
		const push = vi.spyOn(toasts, 'push');

		await run(makeTransfer({ id: 'x1', peer_id: 'b', direction: 'outgoing' }), 'cancel');
		expect(push).not.toHaveBeenCalled();
		await run(makeTransfer({ id: 'x2', peer_id: 'a', direction: 'incoming' }), 'cancel');
		expect(push).not.toHaveBeenCalled();
		await run(makeTransfer({ id: 'x3', peer_id: 'a', direction: 'outgoing' }), 'cancel');
		expect(cancel).toHaveBeenCalledTimes(3);
		expect(push).toHaveBeenCalledTimes(1);
		expect(push.mock.calls[0][0].message).toMatch(
			/^alice uses NodeTalk 0\.1\.x, which does not notice a cancel/
		);
	});
});
