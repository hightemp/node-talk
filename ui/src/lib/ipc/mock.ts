// In-memory backend: deterministic fixtures for tests and a usable UI in a
// plain browser (`pnpm dev:ui`).
import { matchRanges, searchTerms } from '#lib/features/search/search.ts';
import type {
	Backend,
	CoreEvent,
	Draft,
	IdentityInfo,
	IncomingShare,
	LogEvent,
	Message,
	NetworkStatus,
	PeerView,
	LocalJob,
	Transfer,
	Trust
} from './backend.ts';

let seq = 0;
const id = (prefix: string) => `${prefix}-${++seq}`;

export function makePeer(p: Partial<PeerView> & { id: string; nickname: string }): PeerView {
	return {
		fingerprint: `fp-${p.id}`,
		display_name: null,
		trust: 'trusted',
		last_ip: '192.168.1.10',
		last_port: 45823,
		last_seen: 1_736_900_000,
		created_at: 1_736_800_000,
		pubkey: null,
		proto_max: 1,
		caps: [],
		platform: null,
		app_version: '1.0.0',
		pinned: false,
		muted: false,
		allow_downgrade: false,
		online: false,
		connected: false,
		encrypted: false,
		downgrade_rejected: false,
		outdated: false,
		shared_caps: [],
		...p
	};
}

export function makeMessage(m: Partial<Message> & { peer_id: string }): Message {
	return {
		id: id('msg'),
		direction: 'outgoing',
		body: 'hello',
		ts: 1_736_900_000,
		status: 'delivered',
		kind: 'text',
		format: 'plain',
		reply_to: null,
		edited_at: null,
		deleted_at: null,
		reactions: [],
		...m
	};
}

const BULK_LINES = [
	'ok',
	'Sounds good 👍',
	'Can you send the latest build?',
	'Привет! Как дела с отчётом?',
	'The **release** is tagged, see `v1.0.0`.',
	'I will be there in ten minutes.',
	'Long one: the transfer resumed after the Wi-Fi dropped, the checksum matched and the file opened fine on the other laptop, so the resume path works as designed even across a restart of the app. ' +
		'Next I will try the same with a 4 GB archive over the slow access point on the second floor.',
	'- first\n- second\n- third',
	'Lunch?'
];

/**
 * A long, deterministic history for performance runs (T-1302, demo
 * `?bulk=N`): one message every 30 s up to `now`, mixed lengths and
 * directions, every fifth line in Markdown.
 */
export function bulkMessages(peerId: string, count: number, now: number): Message[] {
	return Array.from({ length: count }, (_, i) => {
		const body = BULK_LINES[(i * 7) % BULK_LINES.length];
		return makeMessage({
			id: `bulk-${peerId}-${i}`,
			peer_id: peerId,
			direction: i % 3 === 0 ? 'outgoing' : 'incoming',
			body,
			format: /[*`]|^- /.test(body) ? 'markdown' : 'plain',
			status: 'read',
			ts: now - (count - i) * 30
		});
	});
}

export function makeTransfer(t: Partial<Transfer> & { id: string }): Transfer {
	return {
		message_id: null,
		peer_id: 'a',
		direction: 'incoming',
		file_name: 'file.bin',
		file_size: 100,
		mime: null,
		sha256: null,
		local_path: '/tmp/file.bin',
		bytes_done: 0,
		state: 'active',
		started_at: 1_736_900_000,
		finished_at: null,
		caption: null,
		has_thumb: false,
		width: null,
		height: null,
		chunk_size: 65536,
		share_id: null,
		share_path: null,
		share_mine: false,
		share_replace: false,
		...t
	};
}

export interface MockSeed {
	peers?: PeerView[];
	messages?: Message[];
	transfers?: Transfer[];
	events?: LogEvent[];
	unread?: Record<string, number>;
	identity?: Partial<IdentityInfo>;
	drafts?: Draft[];
	/** Sizes reported by `localFiles` (default 1 KiB). */
	fileSizes?: Record<string, number>;
	network?: Partial<NetworkStatus>;
	/** Thumbnail data URLs by transfer id (T-909). */
	thumbs?: Record<string, string>;
	/** Full picture URLs by transfer id; default: the thumbnail. */
	images?: Record<string, string>;
	/** A share waiting at start, as if it launched the app (T-1105). */
	share?: IncomingShare;
	/** Copies between folders of this device (T-1510). */
	localJobs?: LocalJob[];
}

export interface MockBackend extends Backend {
	/** Delivers a core event to subscribers, as the Rust bridge would. */
	emit(event: CoreEvent): void;
	setUnread(counts: Record<string, number>): void;
	/** Another app shares something, as the Android plugin would. */
	share(share: IncomingShare): void;
	/** Arguments of mutating calls, for assertions. */
	calls: Record<string, unknown[][]>;
}

type Sync<T> = {
	[K in keyof T]: T[K] extends (...args: infer A) => Promise<infer R> ? (...args: A) => R : never;
};

/** Wraps synchronous fakes into the async Backend shape. */
function asAsync<T extends object>(impl: Sync<T>): T {
	return Object.fromEntries(
		Object.entries(impl).map(([k, f]) => [
			k,
			(...a: unknown[]) => Promise.resolve((f as (...x: unknown[]) => unknown)(...a))
		])
	) as T;
}

export function createMockBackend(seed: MockSeed = {}): MockBackend {
	const peers = new Map((seed.peers ?? []).map((p) => [p.id, p]));
	const messages = [...(seed.messages ?? [])];
	// Per-peer order as indices into `messages`, rebuilt when rows are added
	// or removed (replacing a row keeps its index). Keeps paging a long demo
	// history cheap, like the indexed query of the core (T-1302).
	let layout = 0;
	const order = new Map<string, { layout: number; idx: number[] }>();
	const peerOrder = (peerId: string): number[] => {
		let o = order.get(peerId);
		if (!o || o.layout !== layout) {
			const idx = messages.flatMap((m, i) => (m.peer_id === peerId ? [i] : []));
			idx.sort((a, b) => messages[a].ts - messages[b].ts);
			order.set(peerId, (o = { layout, idx }));
		}
		return o.idx;
	};
	const transfers = new Map((seed.transfers ?? []).map((t) => [t.id, t]));
	const log = [...(seed.events ?? [])];
	const hidden = new Set<string>();
	const drafts = new Map((seed.drafts ?? []).map((d) => [d.peer_id, d]));
	let unread = { ...(seed.unread ?? {}) };
	const listeners = new Set<(e: CoreEvent) => void>();
	const shareListeners = new Set<() => void>();
	let pendingShare: IncomingShare | null = seed.share ?? null;
	const calls: Record<string, unknown[][]> = {};
	const record = (name: string, args: unknown[]): void => {
		(calls[name] ??= []).push(args);
	};
	const emit = (e: CoreEvent) => listeners.forEach((l) => l(e));
	const setState = (xid: string, state: Transfer['state']): Transfer => {
		const t: Transfer = { ...(transfers.get(xid) ?? makeTransfer({ id: xid })), state };
		transfers.set(xid, t);
		emit({ kind: 'transfer_updated', transfer: t });
		return t;
	};

	const backend = asAsync<Backend>({
		identity: () => ({
			peer_id: 'me',
			fingerprint: 'f'.repeat(64),
			public_key: 'pk',
			safety_code: '12345 67890 12345 67890 12345 67890 12345 67890 12345 67890 12345 67890',
			nick: 'me',
			...seed.identity
		}),
		peers: () => [...peers.values()],
		unreadCounts: () => Object.entries(unread).map(([peer_id, count]) => ({ peer_id, count })),
		setTrust: (peerId: string, trust: Trust) => {
			record('setTrust', [peerId, trust]);
			const p = peers.get(peerId);
			if (p) emit({ kind: 'peer_updated', peer: { ...p, trust } });
		},
		renamePeer: (peerId, name) => {
			record('renamePeer', [peerId, name]);
			const p = peers.get(peerId);
			if (p) emit({ kind: 'peer_updated', peer: { ...p, display_name: name } });
		},
		setPeerFlags: (peerId, pinned, muted) => {
			record('setPeerFlags', [peerId, pinned, muted]);
			const p = peers.get(peerId);
			if (!p) return;
			const next = { ...p, pinned, muted };
			peers.set(peerId, next);
			emit({ kind: 'peer_updated', peer: next });
		},
		removePeer: (peerId) => {
			record('removePeer', [peerId]);
			if (!peers.delete(peerId)) return;
			delete unread[peerId];
			emit({ kind: 'peer_removed', peer_id: peerId });
		},
		setAllowDowngrade: (peerId: string, allow: boolean) => {
			record('setAllowDowngrade', [peerId, allow]);
			const p = peers.get(peerId);
			if (p) {
				const next = { ...p, allow_downgrade: allow, downgrade_rejected: false };
				peers.set(peerId, next);
				emit({ kind: 'peer_updated', peer: next });
			}
		},
		peerSafetyCode: (peerId) => {
			const p = peers.get(peerId);
			return p?.pubkey
				? '11111 22222 33333 44444 55555 66666 77777 88888 99999 00000 12345 67890'
				: null;
		},
		connectManual: (address) => {
			record('connectManual', [address]);
			const p = makePeer({
				id: id('peer'),
				nickname: address,
				online: true,
				connected: true,
				trust: 'unknown'
			});
			peers.set(p.id, p);
			return p;
		},
		search: (peerId, query, limit) => {
			const terms = searchTerms(query);
			if (!terms.length) return [];
			return messages
				.filter(
					(m) =>
						(peerId === null || m.peer_id === peerId) &&
						m.deleted_at === null &&
						terms.every((t) => matchRanges(m.body, [t]).length > 0)
				)
				.sort((a, b) => b.ts - a.ts)
				.slice(0, limit);
		},
		messages: (peerId, before, limit) => {
			const idx = peerOrder(peerId);
			let end = idx.length;
			if (before) {
				end = -1;
				for (let i = idx.length - 1; i >= 0; i--)
					if (messages[idx[i]].id === before) {
						end = i;
						break;
					}
			}
			return idx.slice(Math.max(0, end - limit), Math.max(0, end)).map((i) => messages[i]);
		},
		sendText: (peerId, body, replyTo) => {
			record('sendText', [peerId, body, replyTo ?? null]);
			const m = makeMessage({
				peer_id: peerId,
				body,
				// Like the core with `chat.markdown` on (the default).
				format: 'markdown',
				reply_to: replyTo ?? null,
				ts: Math.floor(Date.now() / 1000),
				status: 'sent'
			});
			messages.push(m);
			layout++;
			emit({ kind: 'message_upserted', message: m });
			return m;
		},
		markRead: (peerId, msgId) => {
			record('markRead', [peerId, msgId]);
			const i = messages.findIndex((m) => m.id === msgId);
			if (i < 0) return;
			messages[i] = { ...messages[i], status: 'read' };
			if (unread[peerId]) unread = { ...unread, [peerId]: unread[peerId] - 1 };
			emit({ kind: 'message_upserted', message: messages[i] });
		},
		setTyping: (peerId, active) => record('setTyping', [peerId, active]),
		draft: (peerId) => drafts.get(peerId) ?? null,
		saveDraft: (peerId, body, replyTo) => {
			record('saveDraft', [peerId, body, replyTo]);
			if (!body.trim() && !replyTo) drafts.delete(peerId);
			else drafts.set(peerId, { peer_id: peerId, body, reply_to: replyTo, updated_at: 0 });
		},
		editMessage: (msgId, body) => {
			record('editMessage', [msgId, body]);
			const i = messages.findIndex((m) => m.id === msgId);
			if (i < 0) throw new Error(`not found: ${msgId}`);
			const queued = messages[i].status === 'queued';
			const m = {
				...messages[i],
				body,
				edited_at: queued ? null : Math.floor(Date.now() / 1000)
			};
			messages[i] = m;
			emit({ kind: 'message_upserted', message: m });
			return m;
		},
		react: (msgId, emoji, add) => {
			record('react', [msgId, emoji, add]);
			const i = messages.findIndex((m) => m.id === msgId);
			if (i < 0) throw new Error(`not found: ${msgId}`);
			const others = messages[i].reactions.filter(
				(r) => !(r.author === 'self' && r.emoji === emoji)
			);
			const reactions = add
				? [
						...others,
						{ msg_id: msgId, author: 'self', emoji, ts: Math.floor(Date.now() / 1000) }
					]
				: others;
			const m = { ...messages[i], reactions };
			messages[i] = m;
			emit({ kind: 'message_upserted', message: m });
			return m;
		},
		deleteMessage: (msgId, everyone) => {
			record('deleteMessage', [msgId, everyone]);
			const i = messages.findIndex((m) => m.id === msgId);
			if (i < 0) throw new Error(`not found: ${msgId}`);
			const m = messages[i];
			if (everyone && m.status !== 'queued') {
				const gone = { ...m, body: '', deleted_at: Math.floor(Date.now() / 1000) };
				messages[i] = gone;
				emit({ kind: 'message_upserted', message: gone });
			} else {
				messages.splice(i, 1);
				layout++;
				emit({ kind: 'message_removed', peer_id: m.peer_id, msg_id: msgId });
			}
		},
		cancelQueued: (msgId) => {
			record('cancelQueued', [msgId]);
			const i = messages.findIndex((m) => m.id === msgId && m.status === 'queued');
			if (i < 0) return false;
			messages.splice(i, 1);
			layout++;
			return true;
		},
		activeTransfers: () => [...transfers.values()],
		sendFile: (peerId, path) => {
			const t = makeTransfer({
				id: id('xfer'),
				peer_id: peerId,
				direction: 'outgoing',
				local_path: path,
				state: 'pending'
			});
			transfers.set(t.id, t);
			emit({ kind: 'transfer_updated', transfer: t });
			return t;
		},
		acceptFile: (xid, dir) => {
			record('acceptFile', [xid, dir]);
			return setState(xid, 'active');
		},
		rejectFile: (xid) => {
			record('rejectFile', [xid]);
			if (transfers.has(xid)) setState(xid, 'cancelled');
		},
		pauseTransfer: (xid) => {
			record('pauseTransfer', [xid]);
			if (transfers.has(xid)) setState(xid, 'paused');
		},
		resumeTransfer: (xid) => {
			record('resumeTransfer', [xid]);
			if (transfers.has(xid)) setState(xid, 'active');
		},
		cancelTransfer: (xid) => {
			record('cancelTransfer', [xid]);
			if (transfers.has(xid)) setState(xid, 'cancelled');
		},
		recentTransfers: (limit) =>
			[...transfers.values()]
				.filter((t) => !hidden.has(t.id))
				.sort((a, b) => (b.started_at ?? 0) - (a.started_at ?? 0))
				.slice(0, limit),
		localJobs: () => [...(seed.localJobs ?? [])],
		cancelLocalJob: (jid) => {
			record('cancelLocalJob', [jid]);
		},
		clearTransfers: (ids) => {
			record('clearTransfers', [ids]);
			const finished = [...transfers.values()].filter(
				(t) => !['pending', 'active', 'paused'].includes(t.state) && !hidden.has(t.id)
			);
			const targets = finished.filter((t) => !ids || ids.includes(t.id));
			for (const t of targets) hidden.add(t.id);
			return targets.length;
		},
		peerTransfers: (peerId) => [...transfers.values()].filter((t) => t.peer_id === peerId),
		openTransfer: (xid) => record('openTransfer', [xid]),
		transferThumb: (xid) => seed.thumbs?.[xid] ?? null,
		transferImage: (xid) => {
			record('transferImage', [xid]);
			const url = seed.images?.[xid] ?? seed.thumbs?.[xid];
			if (!url) throw new Error(`not a picture: ${xid}`);
			return url;
		},
		revealTransfer: (xid) => record('revealTransfer', [xid]),
		saveTransferAs: (xid, dest) => record('saveTransferAs', [xid, dest]),
		stageFile: (name, data) => {
			record('stageFile', [name, data]);
			return `/outbox/${(calls.stageFile ?? []).length}/${name}`;
		},
		localFiles: (paths) =>
			paths
				.filter((p) => !p.endsWith('/'))
				.map((p) => ({
					path: p,
					name: p.split(/[\\/]/).pop() ?? p,
					size: seed.fileSizes?.[p] ?? 1024
				})),
		networkStatus: () => ({
			discovery: { state: 'active' },
			tcp_port: 45823,
			addresses: ['192.168.1.5'],
			other_addresses: [],
			downloads_dir: '/home/me/Downloads',
			downloads_writable: true,
			identity_conflicts: [],
			local_network: null,
			...seed.network
		}),
		events: (limit) => log.slice(0, limit),
		filteredEvents: (f, limit) =>
			log
				.filter(
					(e) =>
						(!f.kind || e.kind === f.kind) &&
						(!f.peer_id || e.peer_id === f.peer_id) &&
						(!f.level || e.level === f.level)
				)
				.slice(0, limit),
		exportEvents: (dest, format, filter) => {
			record('exportEvents', [dest, format, filter]);
			return log.length;
		},
		onCoreEvent: (cb) => {
			listeners.add(cb);
			return () => {
				listeners.delete(cb);
			};
		},
		takeShare: () => {
			const s = pendingShare;
			pendingShare = null;
			return s;
		},
		onShare: (cb) => {
			shareListeners.add(cb);
			return () => {
				shareListeners.delete(cb);
			};
		}
	});
	return {
		...backend,
		calls,
		emit,
		setUnread: (counts) => (unread = { ...counts }),
		share: (s) => {
			pendingShare = s;
			shareListeners.forEach((l) => l());
		}
	};
}
