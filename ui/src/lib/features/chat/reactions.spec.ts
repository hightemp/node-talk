import { describe, expect, it } from 'vitest';
import { makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { chips, reactState } from './reactions.ts';

const r = (author: string, emoji: string) => ({ msg_id: 'm', author, emoji, ts: 0 });

describe('reaction chips', () => {
	it('groups by emoji in order of appearance and marks yours', () => {
		expect(chips([r('a', '👍'), r('self', '🎉'), r('self', '👍')])).toEqual([
			{ emoji: '👍', count: 2, mine: true, authors: ['a', 'self'] },
			{ emoji: '🎉', count: 1, mine: true, authors: ['self'] }
		]);
		expect(chips([])).toEqual([]);
	});
});

describe('reactState', () => {
	const m = makeMessage({ peer_id: 'a' });
	it('needs a connected peer with the react cap', () => {
		const v2 = makePeer({
			id: 'a',
			nickname: 'alice',
			connected: true,
			encrypted: true,
			pubkey: 'k',
			proto_max: 2,
			caps: ['react'],
			shared_caps: ['react']
		});
		expect(reactState(m, v2)).toEqual({ ok: true });
		expect(reactState(m, { ...v2, connected: false })).toEqual({
			ok: false,
			reason: 'Available while alice is online'
		});
		expect(reactState({ ...m, deleted_at: 1 }, v2)).toBeNull();
		const v1 = makePeer({ id: 'b', nickname: 'bob', connected: true });
		const s = reactState(m, v1);
		expect(s && !s.ok && s.reason).toMatch(/encrypted connection/);
	});
});
