import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LocalJob } from '#lib/ipc/backend.ts';
import {
	createMockBackend,
	makeMessage,
	makePeer,
	makeTransfer,
	type MockBackend
} from '#lib/ipc/mock.ts';
import { TransfersStore, createStores, type Stores } from './index.svelte.ts';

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

	it("counts changes to a peer's shares (T-1511)", () => {
		expect(stores.peers.sharesVersion('a')).toBe(0);
		backend.emit({ kind: 'remote_shares_changed', peer_id: 'a' });
		backend.emit({ kind: 'remote_shares_changed', peer_id: 'a' });
		expect(stores.peers.sharesVersion('a')).toBe(2);
		expect(stores.peers.sharesVersion('b')).toBe(0);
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

	it('a command reply never replaces a newer event (T-1601)', async () => {
		await stores.chats.open('a');
		const sent = makeMessage({ id: 'fast', peer_id: 'a', ts: 3000, status: 'sent' });
		// The peer acks before the reply to send_text reaches the UI.
		backend.sendText = () => {
			backend.emit({ kind: 'message_upserted', message: { ...sent, status: 'delivered' } });
			return Promise.resolve(sent);
		};
		await stores.chats.send('a', 'hello');
		expect(stores.chats.messages('a').find((m) => m.id === 'fast')?.status).toBe('delivered');

		const edited = { ...sent, status: 'read' as const, body: 'new', edited_at: 3001 };
		backend.editMessage = () => {
			backend.emit({ kind: 'message_upserted', message: { ...edited, reactions: [] } });
			backend.emit({
				kind: 'message_upserted',
				message: {
					...edited,
					reactions: [{ msg_id: 'fast', author: 'a', emoji: '👍', ts: 3002 }]
				}
			});
			return Promise.resolve({ ...edited, status: 'delivered' as const });
		};
		await stores.chats.edit('fast', 'new');
		const m = stores.chats.messages('a').find((x) => x.id === 'fast');
		expect(m?.status).toBe('read');
		expect(m?.reactions).toEqual([{ msg_id: 'fast', author: 'a', emoji: '👍', ts: 3002 }]);
	});

	it('keeps events that arrive while a chat loads (T-1617)', async () => {
		const real = backend.messages.bind(backend);
		let release = () => {};
		backend.messages = (...args) =>
			new Promise((resolve) => {
				release = () => void real(...args).then(resolve);
			});
		const opening = stores.chats.open('a');
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({ id: 'during', peer_id: 'a', ts: 5000 })
		});
		release();
		await opening;
		expect(stores.chats.messages('a').at(-1)?.id).toBe('during');
	});

	it('forgets the history of a removed peer (T-1617)', async () => {
		await stores.chats.open('a');
		expect(stores.chats.messages('a').length).toBe(50);
		backend.emit({ kind: 'peer_removed', peer_id: 'a' });
		expect(stores.chats.messages('a')).toEqual([]);
		backend.messages = () => Promise.resolve([]);
		await stores.chats.open('a');
		expect(stores.chats.messages('a')).toEqual([]);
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

	it('searches and reveals old messages (T-811)', async () => {
		const many = Array.from({ length: 700 }, (_, i) =>
			makeMessage({
				id: `m${i}`,
				peer_id: 'a',
				ts: i + 1,
				body: i === 3 ? 'find the needle' : 'hay'
			})
		);
		const b = createMockBackend({
			peers: [makePeer({ id: 'a', nickname: 'a' })],
			messages: many
		});
		const st = createStores(b);
		await st.start();
		expect((await st.chats.search('a', 'NEEDLE')).map((m) => m.id)).toEqual(['m3']);
		expect(await st.chats.search(null, 'nothing')).toEqual([]);
		await st.chats.open('a');
		expect(st.chats.messages('a').some((m) => m.id === 'm3')).toBe(false);
		expect(await st.chats.reveal('a', 'm3')).toBe(true);
		expect(st.chats.messages('a')[0].id).toBe('m0');
		expect(await st.chats.reveal('a', 'gone')).toBe(false);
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

describe('TransfersStore (T-805)', () => {
	function setup() {
		const backend = createMockBackend({
			transfers: [
				makeTransfer({ id: 'd', peer_id: 'a', message_id: 'm1', state: 'done' }),
				makeTransfer({ id: 'p', peer_id: 'a', message_id: 'm2', state: 'pending' }),
				makeTransfer({ id: 'o', peer_id: 'b', message_id: 'm3', state: 'done' })
			]
		});
		let clock = 0;
		const store = new TransfersStore(backend, () => clock);
		const unsub = backend.onCoreEvent((e) => store.handle(e));
		return { backend, store, unsub, tick: (ms: number) => (clock += ms) };
	}

	it('loads the transfers of one chat and indexes them by message', async () => {
		const { store } = setup();
		await store.loadPeer('a');
		expect(store.byMessage('m1')?.id).toBe('d');
		expect(store.byMessage('m2')?.state).toBe('pending');
		expect(store.byMessage('m3')).toBeUndefined();
	});

	it('runs actions through the backend and follows the resulting events', async () => {
		const { backend, store } = setup();
		await store.loadPeer('a');
		await store.accept('p', '/chosen');
		expect(backend.calls.acceptFile).toEqual([['p', '/chosen']]);
		expect(store.get('p')?.state).toBe('active');
		await store.pause('p');
		expect(store.get('p')?.state).toBe('paused');
		await store.resume('p');
		expect(store.get('p')?.state).toBe('active');
		await store.cancel('p');
		expect(store.get('p')?.state).toBe('cancelled');
		await store.open('d');
		await store.reveal('d');
		await store.saveAs('d', '/copy.bin');
		expect(backend.calls.openTransfer).toEqual([['d']]);
		expect(backend.calls.revealTransfer).toEqual([['d']]);
		expect(backend.calls.saveTransferAs).toEqual([['d', '/copy.bin']]);
		await store.reject('x');
		expect(backend.calls.rejectFile).toEqual([['x']]);
	});

	it('follows copies between folders of this device (T-1510)', async () => {
		const job = (over: Partial<LocalJob>): LocalJob => ({
			id: 'j',
			name: 'Photos',
			from: '/home/me/Photos',
			to: '/mnt/usb/Photos',
			remove_source: false,
			state: 'running',
			bytes_done: 0,
			bytes_total: 100,
			files_done: 0,
			files_total: 3,
			error: null,
			started_at: 5,
			finished_at: null,
			...over
		});
		const backend = createMockBackend({
			localJobs: [job({ id: 'old', state: 'done', started_at: 1 })]
		});
		const store = new TransfersStore(backend);
		void backend.onCoreEvent((e) => store.handle(e));
		await store.loadRecent();
		expect(store.localJobs.map((j) => j.id)).toEqual(['old']);
		backend.emit({ kind: 'local_job_updated', job: job({ bytes_done: 40 }) });
		expect(store.localJobs.map((j) => j.id)).toEqual(['j', 'old']);
		expect(store.localJob('j')?.bytes_done).toBe(40);
		await store.cancelLocal('j');
		expect(backend.calls.cancelLocalJob).toEqual([['j']]);
		// Clearing also hides finished jobs.
		await store.clear();
		expect(store.localJobs.map((j) => j.id)).toEqual(['j']);
	});

	it('loads recent transfers and clears finished ones from the list (T-807)', async () => {
		const { backend, store } = setup();
		await store.loadRecent();
		expect(store.list.map((t) => t.id).sort()).toEqual(['d', 'o', 'p']);
		await store.clear(['d', 'p']);
		expect(backend.calls.clearTransfers).toEqual([[['d']]]);
		expect(store.list.map((t) => t.id).sort()).toEqual(['o', 'p']);
		// Chat file cards still find the cleared transfer.
		expect(store.byMessage('m1')?.id).toBe('d');
		await store.clear();
		expect(backend.calls.clearTransfers?.[1]).toEqual([null]);
		expect(store.list.map((t) => t.id)).toEqual(['p']);
	});

	it('measures speed from progress events and forgets it when done', () => {
		const { backend, store, tick } = setup();
		const send = (bytes_done: number, state: 'active' | 'done' = 'active') =>
			backend.emit({
				kind: 'transfer_updated',
				transfer: makeTransfer({ id: 's', file_size: 100_000, bytes_done, state })
			});
		send(0);
		expect(store.rate('s')).toBeNull();
		for (let i = 1; i <= 5; i++) {
			tick(1000);
			send(i * 10_000);
		}
		expect(store.rate('s')).toBeGreaterThan(5000);
		send(100_000, 'done');
		expect(store.rate('s')).toBeNull();
	});
});

describe('Outbox (T-806)', () => {
	async function setup() {
		const backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice' }),
				makePeer({ id: 'b', nickname: 'bob' })
			]
		});
		const stores = createStores(backend);
		await stores.start();
		return { backend, stores, outbox: stores.outbox };
	}

	it('stages dropped files per peer, skipping duplicates', async () => {
		const { outbox } = await setup();
		expect(await outbox.stage('a', ['/x/one.txt', '/x/two.png'])).toBe(2);
		expect(await outbox.stage('a', ['/x/one.txt', '/x/three.zip'])).toBe(2);
		expect(outbox.peerId).toBe('a');
		expect(outbox.files.map((f) => f.name)).toEqual(['one.txt', 'two.png', 'three.zip']);
		outbox.remove('/x/two.png');
		expect(outbox.files).toHaveLength(2);
		// Another chat starts a fresh selection.
		outbox.caption = 'hi';
		await outbox.stage('b', ['/y/z.txt']);
		expect([outbox.peerId, outbox.files.length, outbox.caption]).toEqual(['b', 1, '']);
		outbox.clear();
		expect([outbox.peerId, outbox.files.length]).toEqual([null, 0]);
		expect(await outbox.stage('a', [])).toBe(0);
		expect(outbox.peerId).toBeNull();
	});

	it('writes pasted data to files first', async () => {
		const { backend, outbox } = await setup();
		const file = new File([new Uint8Array([1, 2, 3])], 'image.png', { type: 'image/png' });
		await outbox.stagePasted('a', [file]);
		expect(backend.calls.stageFile).toEqual([['image.png', new Uint8Array([1, 2, 3])]]);
		expect(outbox.files.map((f) => f.path)).toEqual(['/outbox/1/image.png']);
	});

	it('sends every file, then the caption as a message', async () => {
		const { stores, outbox } = await setup();
		await stores.chats.open('a');
		await outbox.stage('a', ['/x/one.txt', '/x/two.png']);
		outbox.caption = '  weekend photos ';
		await outbox.send();
		const out = stores.transfers.list.filter((t) => t.direction === 'outgoing');
		expect(out.map((t) => t.local_path).sort()).toEqual(['/x/one.txt', '/x/two.png']);
		expect(stores.chats.messages('a').at(-1)?.body).toBe('weekend photos');
		expect([outbox.peerId, outbox.files.length, outbox.caption]).toEqual([null, 0, '']);
	});
});

describe('EventsStore filters (T-808)', () => {
	it('loads matching events from the core and keeps live ones that match', async () => {
		const ev = (id: number, level: 'info' | 'error', kind: string, peer_id: string | null) => ({
			id,
			ts: id,
			level,
			kind,
			peer_id,
			text: null
		});
		const backend = createMockBackend({
			events: [
				ev(3, 'error', 'file_failed', 'a'),
				ev(2, 'info', 'peer_lost', 'b'),
				ev(1, 'info', 'peer_lost', 'a')
			]
		});
		const stores = createStores(backend);
		await stores.start();
		expect(stores.events.items.map((e) => e.id)).toEqual([3, 2, 1]);
		await stores.events.setFilter({ level: null, kind: 'peer_lost', peer_id: 'a' });
		expect(stores.events.items.map((e) => e.id)).toEqual([1]);
		backend.emit({ kind: 'event_logged', event: ev(4, 'info', 'peer_lost', 'b') });
		backend.emit({ kind: 'event_logged', event: ev(5, 'info', 'peer_lost', 'a') });
		expect(stores.events.items.map((e) => e.id)).toEqual([5, 1]);
		await stores.events.exportTo('/tmp/x.csv', 'csv');
		expect(backend.calls.exportEvents).toEqual([
			['/tmp/x.csv', 'csv', { level: null, kind: 'peer_lost', peer_id: 'a' }]
		]);
		stores.stop();
	});
});

describe('HealthStore (T-814)', () => {
	it('loads network status and flags problems', async () => {
		const backend = createMockBackend({
			network: {
				discovery: { state: 'failed', error: 'port busy' },
				downloads_writable: false
			}
		});
		const stores = createStores(backend);
		expect(stores.health.discoveryFailed).toBe(false);
		await stores.start();
		expect(stores.health.status?.tcp_port).toBe(45823);
		expect(stores.health.discoveryFailed).toBe(true);
		expect(stores.health.downloadsBlocked).toBe(true);
		stores.stop();
	});

	it('keeps the last status when the core cannot answer', async () => {
		const backend = createMockBackend();
		const stores = createStores(backend);
		await stores.health.load();
		backend.networkStatus = () => Promise.reject(new Error('down'));
		await stores.health.load();
		expect(stores.health.status?.discovery.state).toBe('active');
	});
});
