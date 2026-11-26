import { describe, expect, it } from 'vitest';
import { makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { changeState, isOwnText } from './changes.ts';

const v2 = makePeer({
	id: 'a',
	nickname: 'alice',
	connected: true,
	encrypted: true,
	pubkey: 'k',
	proto_max: 2,
	caps: ['edit', 'delete'],
	shared_caps: ['edit', 'delete']
});
const own = makeMessage({ peer_id: 'a', direction: 'outgoing', status: 'sent', body: 'x' });

describe('changeState', () => {
	it('offers changes only on your own text messages', () => {
		expect(isOwnText(own)).toBe(true);
		expect(changeState({ ...own, direction: 'incoming' }, v2, 'edit')).toBeNull();
		expect(changeState({ ...own, kind: 'file' }, v2, 'edit')).toBeNull();
		expect(changeState({ ...own, deleted_at: 1 }, v2, 'delete')).toBeNull();
	});

	it('allows them with a connected v2 peer, or for unsent messages', () => {
		expect(changeState(own, v2, 'edit')).toEqual({ ok: true });
		const v1 = makePeer({ id: 'b', nickname: 'bob', connected: true });
		expect(changeState({ ...own, status: 'queued' }, v1, 'delete')).toEqual({ ok: true });
	});

	it('explains why not', () => {
		expect(changeState(own, { ...v2, connected: false, encrypted: false }, 'edit')).toEqual({
			ok: false,
			reason: 'Available while alice is online'
		});
		const v1 = makePeer({ id: 'b', nickname: 'bob', connected: true });
		const state = changeState(own, v1, 'edit');
		expect(state && !state.ok && state.reason).toMatch(/encrypted connection/);
	});
});
