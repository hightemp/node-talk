import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	createMockBackend,
	makeMessage,
	makePeer,
	makeTransfer,
	type MockBackend
} from '#lib/ipc/mock.ts';
import { createStores, type Stores } from './index.svelte.ts';

describe('stores', () => {
	let backend: MockBackend;
	let stores: Stores;

	beforeEach(async () => {
		vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'b', nickname: 'bob', online: false }),
				makePeer({ id: 'a', nickname: 'alice', online: true }),
				makePeer({ id: 'c', nickname: 'carol', pinned: true })
			],
			messages: Array.from({ length: 80 }, (_, i) =>
				makeMessage({ id: `m${i}`, peer_id: 'a', ts: 1000 + i, body: `msg ${i}` })
			),
			unread: { a: 2 }
		});
		stores = createStores(backend);
		await stores.start();
	});

	afterEach(() => {
		stores.stop();
		vi.useRealTimers();
	});

	it('loads peers sorted: pinned, online, then by name', () => {
		expect(stores.peers.sorted.map((p) => p.id)).toEqual(['c', 'a', 'b']);
		expect(stores.peers.unread('a')).toBe(2);
		expect(stores.peers.totalUnread).toBe(2);
	});

	it('applies peer updates and collects trust requests', async () => {
		backend.emit({
			kind: 'peer_updated',
			peer: makePeer({ id: 'b', nickname: 'bob', online: true })
		});
		expect(stores.peers.get('b')?.online).toBe(true);
		expect(stores.peers.sorted.map((p) => p.id)).toEqual(['c', 'a', 'b']);
		const newcomer = makePeer({ id: 'z', nickname: 'zed' });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'new' });
		expect(stores.peers.trustRequests.map((r) => r.peer.id)).toEqual(['z']);
		await stores.peers.setTrust('z', 'trusted');
		expect(stores.peers.trustRequests).toEqual([]);
		expect(backend.calls.setTrust).toEqual([['z', 'trusted']]);
	});

	it('pins, mutes and removes peers', async () => {
		await stores.peers.setFlags('b', { pinned: true });
		expect(backend.calls.setPeerFlags).toEqual([['b', true, false]]);
		expect(stores.peers.sorted.map((p) => p.id)).toEqual(['b', 'c', 'a']);
		await stores.peers.setFlags('b', { muted: true });
		expect(backend.calls.setPeerFlags.at(-1)).toEqual(['b', true, true]);
		await stores.peers.remove('a');
		expect(stores.peers.get('a')).toBeUndefined();
		expect(stores.peers.unread('a')).toBe(0);
		expect(stores.peers.sorted.map((p) => p.id)).toEqual(['b', 'c']);
		expect(await stores.peers.safetyCode('b')).toBeNull();
	});

	it('pages chat history and keeps messages ordered', async () => {
		await stores.chats.open('a');
		expect(stores.chats.messages('a').length).toBe(50);
		expect(stores.chats.messages('a')[0].id).toBe('m30');
		expect(stores.chats.hasMore('a')).toBe(true);
		await stores.chats.loadOlder('a');
		expect(stores.chats.messages('a').length).toBe(80);
		expect(stores.chats.hasMore('a')).toBe(false);
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({ id: 'late', peer_id: 'a', ts: 1500 })
		});
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({ id: 'm79', peer_id: 'a', ts: 1079, status: 'read' })
		});
		const list = stores.chats.messages('a');
		expect(list.at(-1)?.id).toBe('late');
		expect(list.find((m) => m.id === 'm79')?.status).toBe('read');
		expect(list.length).toBe(81);
	});

	it('sends messages and refreshes unread counts after incoming ones', async () => {
		await stores.chats.open('a');
		const sent = await stores.chats.send('a', 'hello');
		expect(stores.chats.messages('a').at(-1)?.id).toBe(sent.id);
		backend.setUnread({ a: 3 });
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({ peer_id: 'a', direction: 'incoming', ts: 2000 })
		});
		await vi.advanceTimersByTimeAsync(200);
		expect(stores.peers.unread('a')).toBe(3);
	});

	it('cancels queued messages', async () => {
		const b = createMockBackend({
			peers: [makePeer({ id: 'a', nickname: 'a' })],
			messages: [
				makeMessage({ id: 'q1', peer_id: 'a', ts: 1, status: 'queued' }),
				makeMessage({ id: 's1', peer_id: 'a', ts: 2, status: 'sent' })
			]
		});
		const st = createStores(b);
		await st.start();
		await st.chats.open('a');
		expect(await st.chats.cancel('a', 's1')).toBe(false);
		expect(await st.chats.cancel('a', 'q1')).toBe(true);
		expect(st.chats.messages('a').map((m) => m.id)).toEqual(['s1']);
		st.stop();
	});

	it('typing indicators expire', () => {
		backend.emit({ kind: 'typing', peer_id: 'a', active: true });
		expect(stores.chats.isTyping('a')).toBe(true);
		vi.advanceTimersByTime(7000);
		expect(stores.chats.isTyping('a')).toBe(false);
		backend.emit({ kind: 'typing', peer_id: 'a', active: true });
		backend.emit({ kind: 'typing', peer_id: 'a', active: false });
		expect(stores.chats.isTyping('a')).toBe(false);
	});

	it('tracks transfers and events', () => {
		backend.emit({
			kind: 'transfer_updated',
			transfer: makeTransfer({ id: 't1', bytes_done: 10 })
		});
		backend.emit({
			kind: 'transfer_updated',
			transfer: makeTransfer({ id: 't1', bytes_done: 99 })
		});
		expect(stores.transfers.get('t1')?.bytes_done).toBe(99);
		expect(stores.transfers.list.length).toBe(1);
		backend.emit({
			kind: 'event_logged',
			event: { id: 7, ts: 1, level: 'info', kind: 'peer_lost', peer_id: 'a', text: null }
		});
		expect(stores.events.items[0].id).toBe(7);
	});

	it('stop() unsubscribes from the backend', () => {
		stores.stop();
		backend.emit({ kind: 'peer_updated', peer: makePeer({ id: 'n', nickname: 'new' }) });
		expect(stores.peers.get('n')).toBeUndefined();
	});
});
