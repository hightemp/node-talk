// Reactive projections of the core (T-709). The core is the source of
// truth; stores load snapshots and patch them from core events.
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import type {
	Backend,
	CoreEvent,
	Draft,
	LogEvent,
	Message,
	PeerView,
	LocalJob,
	Transfer,
	Trust
} from '#lib/ipc/backend.ts';
import type { EventFilter, ExportFormat, NetworkStatus, TrustReason } from '#lib/ipc/bindings.ts';
import { SpeedMeter } from '#lib/features/transfers/progress.ts';
import { Outbox } from './outbox.svelte.ts';
import { ShareInbox } from './share.svelte.ts';

export { Outbox, ShareInbox };

const PAGE = 50;
/** History page size while looking for a search hit. */
const REVEAL_PAGE = 500;
const SEARCH_LIMIT = 200;
const TYPING_TIMEOUT_MS = 6000;
const UNREAD_REFRESH_MS = 100;
/** Events the log screen keeps in memory (virtualized). */
const MAX_EVENTS = 5000;

const shownName = (p: PeerView) => p.display_name || p.nickname;

export class PeersStore {
	#byId = new SvelteMap<string, PeerView>();
	#unread = new SvelteMap<string, number>();
	#sharesChanged = new SvelteMap<string, number>();
	trustRequests = $state<{ peer: PeerView; reason: TrustReason }[]>([]);
	#refresh: ReturnType<typeof setTimeout> | undefined;

	constructor(private backend: Backend) {}

	sorted = $derived(
		[...this.#byId.values()].sort(
			(a, b) =>
				Number(b.pinned) - Number(a.pinned) ||
				Number(b.online) - Number(a.online) ||
				shownName(a).localeCompare(shownName(b))
		)
	);

	totalUnread = $derived([...this.#unread.values()].reduce((a, b) => a + b, 0));

	get(id: string): PeerView | undefined {
		return this.#byId.get(id);
	}

	unread(id: string): number {
		return this.#unread.get(id) ?? 0;
	}

	async load(): Promise<void> {
		const [peers] = await Promise.all([this.backend.peers(), this.refreshUnread()]);
		this.#byId.clear();
		for (const p of peers) this.#byId.set(p.id, p);
	}

	async refreshUnread(): Promise<void> {
		const counts = await this.backend.unreadCounts();
		this.#unread.clear();
		for (const c of counts) this.#unread.set(c.peer_id, c.count);
	}

	scheduleUnreadRefresh(): void {
		clearTimeout(this.#refresh);
		this.#refresh = setTimeout(() => void this.refreshUnread(), UNREAD_REFRESH_MS);
	}

	async setTrust(id: string, trust: Trust): Promise<void> {
		await this.backend.setTrust(id, trust);
		this.dismissTrust(id);
	}

	/** "Reject" (T-809): hides the request, trust stays `unknown`. */
	dismissTrust(id: string): void {
		this.trustRequests = this.trustRequests.filter((r) => r.peer.id !== id);
	}

	rename(id: string, name: string | null): Promise<void> {
		return this.backend.renamePeer(id, name);
	}

	/** Changes pin and/or mute, keeping the other flag. */
	setFlags(id: string, flags: { pinned?: boolean; muted?: boolean }): Promise<void> {
		const p = this.#byId.get(id);
		if (!p) return Promise.resolve();
		return this.backend.setPeerFlags(id, flags.pinned ?? p.pinned, flags.muted ?? p.muted);
	}

	remove(id: string): Promise<void> {
		return this.backend.removePeer(id);
	}

	setAllowDowngrade(id: string, allow: boolean): Promise<void> {
		return this.backend.setAllowDowngrade(id, allow);
	}

	safetyCode(id: string): Promise<string | null> {
		return this.backend.peerSafetyCode(id);
	}

	connectManual(address: string): Promise<PeerView> {
		return this.backend.connectManual(address);
	}

	/** Grows each time a peer says its shares for us changed (T-1511). */
	sharesVersion(id: string): number {
		return this.#sharesChanged.get(id) ?? 0;
	}

	handle(e: CoreEvent): void {
		if (e.kind === 'remote_shares_changed')
			this.#sharesChanged.set(e.peer_id, this.sharesVersion(e.peer_id) + 1);
		if (e.kind === 'peer_updated') this.#byId.set(e.peer.id, e.peer);
		if (e.kind === 'peer_removed') {
			this.#byId.delete(e.peer_id);
			this.#unread.delete(e.peer_id);
			this.trustRequests = this.trustRequests.filter((r) => r.peer.id !== e.peer_id);
		}
		if (e.kind === 'trust_requested') {
			this.#byId.set(e.peer.id, e.peer);
			this.trustRequests = [
				...this.trustRequests.filter((r) => r.peer.id !== e.peer.id),
				{ peer: e.peer, reason: e.reason }
			];
		}
		if (e.kind === 'message_upserted' && e.message.direction === 'incoming')
			this.scheduleUnreadRefresh();
	}

	dispose(): void {
		clearTimeout(this.#refresh);
	}
}

const byTime = (a: Message, b: Message) => a.ts - b.ts;

export class ChatStore {
	#messages = new SvelteMap<string, Message[]>();
	#more = new SvelteMap<string, boolean>();
	#typing = new SvelteMap<string, boolean>();
	// Chats whose first page is loading, and events for them meanwhile.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	#opening = new Map<string, Promise<void>>();
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	#early = new Map<string, Message[]>();
	// Timer handles are bookkeeping, not UI state: a plain Map is intended.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	#typingTimers = new Map<string, ReturnType<typeof setTimeout>>();

	constructor(private backend: Backend) {}

	messages(peerId: string): Message[] {
		return this.#messages.get(peerId) ?? [];
	}

	hasMore(peerId: string): boolean {
		return this.#more.get(peerId) ?? false;
	}

	isTyping(peerId: string): boolean {
		return this.#typing.get(peerId) ?? false;
	}

	/** Loads the latest page (once per peer). */
	async open(peerId: string): Promise<void> {
		if (this.#messages.has(peerId)) return;
		let loading = this.#opening.get(peerId);
		if (!loading) {
			loading = this.#load(peerId).finally(() => this.#opening.delete(peerId));
			this.#opening.set(peerId, loading);
		}
		await loading;
	}

	/** The first page, with what changed while it loaded (T-1617). */
	async #load(peerId: string): Promise<void> {
		const early: Message[] = [];
		this.#early.set(peerId, early);
		try {
			const page = await this.backend.messages(peerId, null, PAGE);
			if (this.#early.get(peerId) !== early) return; // removed meanwhile
			const merged = [...page];
			for (const m of early) {
				const i = merged.findIndex((x) => x.id === m.id);
				if (i >= 0) merged[i] = m;
				else merged.push(m);
			}
			this.#messages.set(peerId, merged.sort(byTime));
			this.#more.set(peerId, page.length === PAGE);
		} finally {
			if (this.#early.get(peerId) === early) this.#early.delete(peerId);
		}
	}

	async loadOlder(peerId: string, size = PAGE): Promise<void> {
		const current = this.messages(peerId);
		if (!current.length || !this.hasMore(peerId)) return;
		const page = await this.backend.messages(peerId, current[0].id, size);
		this.#messages.set(peerId, [...page, ...current]);
		this.#more.set(peerId, page.length === size);
	}

	/** Full-text search (T-811) in one chat or all (`null`), newest first. */
	search(peerId: string | null, query: string, limit = SEARCH_LIMIT): Promise<Message[]> {
		return this.backend.search(peerId, query, limit);
	}

	/** Loads history until `msgId` is in memory (jump to a search hit). */
	async reveal(peerId: string, msgId: string): Promise<boolean> {
		await this.open(peerId);
		const has = () => this.messages(peerId).some((m) => m.id === msgId);
		while (!has() && this.hasMore(peerId)) await this.loadOlder(peerId, REVEAL_PAGE);
		return has();
	}

	async send(peerId: string, body: string, replyTo: string | null = null): Promise<Message> {
		const m = await this.backend.sendText(peerId, body, replyTo);
		this.#reply(m);
		return m;
	}

	draft(peerId: string): Promise<Draft | null> {
		return this.backend.draft(peerId);
	}

	saveDraft(peerId: string, body: string, replyTo: string | null): Promise<void> {
		return this.backend.saveDraft(peerId, body, replyTo);
	}

	/** Cancels a queued message; the core sends no event, so drop it here. */
	async cancel(peerId: string, msgId: string): Promise<boolean> {
		const removed = await this.backend.cancelQueued(msgId);
		if (removed)
			this.#messages.set(
				peerId,
				this.messages(peerId).filter((m) => m.id !== msgId)
			);
		return removed;
	}

	markRead(peerId: string, msgId: string): Promise<void> {
		return this.backend.markRead(peerId, msgId);
	}

	async edit(msgId: string, body: string): Promise<Message> {
		const m = await this.backend.editMessage(msgId, body);
		this.#reply(m);
		return m;
	}

	async react(msgId: string, emoji: string, add: boolean): Promise<Message> {
		const m = await this.backend.react(msgId, emoji, add);
		this.#reply(m);
		return m;
	}

	/** Removal arrives as an event; "for everyone" as an update. */
	delete(msgId: string, everyone: boolean): Promise<void> {
		return this.backend.deleteMessage(msgId, everyone);
	}

	/** Your latest text message you could edit, for ↑ in the composer. */
	lastEditable(peerId: string): Message | undefined {
		return this.messages(peerId).findLast(
			(m) => m.direction === 'outgoing' && m.kind === 'text' && m.deleted_at === null
		);
	}

	setTyping(peerId: string, active: boolean): Promise<void> {
		return this.backend.setTyping(peerId, active);
	}

	#upsert(m: Message): void {
		const list = this.#messages.get(m.peer_id);
		if (!list) {
			// Not opened yet (loaded on demand), or its first page is loading.
			this.#early.get(m.peer_id)?.push(m);
			return;
		}
		const i = list.findIndex((x) => x.id === m.id);
		const next = i >= 0 ? list.with(i, m) : [...list, m].sort(byTime);
		this.#messages.set(m.peer_id, next);
	}

	/**
	 * A command's reply: the core also sends an event for every change, so
	 * a reply only adds a message the UI does not have yet. One that
	 * arrives after a newer event must not undo it (T-1601).
	 */
	#reply(m: Message): void {
		if (!this.messages(m.peer_id).some((x) => x.id === m.id)) this.#upsert(m);
	}

	#setTyping(peerId: string, active: boolean): void {
		clearTimeout(this.#typingTimers.get(peerId));
		this.#typing.set(peerId, active);
		if (active)
			this.#typingTimers.set(
				peerId,
				setTimeout(() => this.#typing.set(peerId, false), TYPING_TIMEOUT_MS)
			);
	}

	handle(e: CoreEvent): void {
		if (e.kind === 'message_upserted') {
			this.#upsert(e.message);
			if (e.message.direction === 'incoming') this.#setTyping(e.message.peer_id, false);
		}
		if (e.kind === 'typing') this.#setTyping(e.peer_id, e.active);
		if (e.kind === 'peer_removed') {
			// Its history is gone; a peer coming back starts afresh (T-1617).
			this.#messages.delete(e.peer_id);
			this.#more.delete(e.peer_id);
			this.#early.delete(e.peer_id);
		}
		if (e.kind === 'message_removed') {
			const list = this.#messages.get(e.peer_id);
			if (list)
				this.#messages.set(
					e.peer_id,
					list.filter((m) => m.id !== e.msg_id)
				);
		}
	}

	dispose(): void {
		this.#typingTimers.forEach((t) => clearTimeout(t));
	}
}

/** How many past transfers the transfers screen loads. */
export const RECENT_TRANSFERS = 500;

export class TransfersStore {
	#byId = new SvelteMap<string, Transfer>();
	#byMessage = new SvelteMap<string, string>();
	#rates = new SvelteMap<string, number>();
	/** Hidden from the transfers screen by "clear"; chat cards keep them. */
	#cleared = new SvelteSet<string>();
	#meter = new SpeedMeter();

	constructor(
		private backend: Backend,
		private now: () => number = () => performance.now()
	) {}

	list = $derived(
		[...this.#byId.values()]
			.filter((t) => !this.#cleared.has(t.id))
			.sort((a, b) => (b.started_at ?? 0) - (a.started_at ?? 0))
	);

	get(id: string): Transfer | undefined {
		return this.#byId.get(id);
	}

	#thumbs = new SvelteMap<string, string | null>();

	/** Thumbnail data URL, loaded once per transfer (T-909). */
	async thumb(id: string): Promise<string | null> {
		const known = this.#thumbs.get(id);
		if (known !== undefined) return known;
		const url = await this.backend.transferThumb(id).catch(() => null);
		this.#thumbs.set(id, url);
		return url;
	}

	/** URL of the finished picture for the viewer. */
	image(id: string): Promise<string> {
		return this.backend.transferImage(id);
	}

	/** Every known transfer of one peer, "cleared" ones included (peer card). */
	ofPeer(peerId: string): Transfer[] {
		return [...this.#byId.values()].filter((x) => x.peer_id === peerId);
	}

	byMessage(msgId: string): Transfer | undefined {
		const id = this.#byMessage.get(msgId);
		return id === undefined ? undefined : this.#byId.get(id);
	}

	/** Smoothed speed in bytes/s while a transfer runs, else null. */
	rate(id: string): number | null {
		return this.#rates.get(id) ?? null;
	}

	#put(t: Transfer): void {
		this.#byId.set(t.id, t);
		if (t.message_id && this.#byMessage.get(t.message_id) !== t.id)
			this.#byMessage.set(t.message_id, t.id);
	}

	async load(): Promise<void> {
		for (const t of await this.backend.activeTransfers()) this.#put(t);
	}

	/** Every transfer of one chat, finished ones included (file cards). */
	async loadPeer(peerId: string): Promise<void> {
		for (const t of await this.backend.peerTransfers(peerId)) this.#put(t);
	}

	/** Recent transfers for the transfers screen (T-807). */
	async loadRecent(limit = RECENT_TRANSFERS): Promise<void> {
		for (const t of await this.backend.recentTransfers(limit)) this.#put(t);
		for (const j of await this.backend.localJobs()) this.#jobs.set(j.id, j);
	}

	#jobs = new SvelteMap<string, LocalJob>();

	/** Copies between folders of this device (T-1510), newest first. */
	localJobs = $derived(
		[...this.#jobs.values()]
			.filter((j) => !this.#cleared.has(j.id))
			.sort((a, b) => b.started_at - a.started_at || b.id.localeCompare(a.id))
	);

	localJob(id: string): LocalJob | undefined {
		return this.#jobs.get(id);
	}

	cancelLocal = (id: string) => this.backend.cancelLocalJob(id);

	/** Hides finished transfers from `list`: the given ones, or all. */
	async clear(ids?: string[]): Promise<void> {
		const finished = (t: Transfer | undefined) =>
			!!t && t.state !== 'pending' && t.state !== 'active' && t.state !== 'paused';
		const targets = ids
			? ids.filter((id) => finished(this.#byId.get(id)))
			: [...this.#byId.values()].filter(finished).map((t) => t.id);
		// Finished copies on this device are only in memory: hidden here.
		for (const j of this.#jobs.values())
			if (j.state !== 'running' && (!ids || ids.includes(j.id))) this.#cleared.add(j.id);
		if (ids && !targets.length) return;
		await this.backend.clearTransfers(ids ? targets : null);
		for (const id of targets) this.#cleared.add(id);
	}

	/** Offers a local file to a peer. */
	async send(peerId: string, path: string): Promise<Transfer> {
		const t = await this.backend.sendFile(peerId, path);
		this.#put(t);
		return t;
	}

	async accept(id: string, dir: string | null = null): Promise<void> {
		this.#put(await this.backend.acceptFile(id, dir));
	}

	reject = (id: string) => this.backend.rejectFile(id);
	pause = (id: string) => this.backend.pauseTransfer(id);
	resume = (id: string) => this.backend.resumeTransfer(id);
	cancel = (id: string) => this.backend.cancelTransfer(id);
	open = (id: string) => this.backend.openTransfer(id);
	reveal = (id: string) => this.backend.revealTransfer(id);
	saveAs = (id: string, dest: string) => this.backend.saveTransferAs(id, dest);

	handle(e: CoreEvent): void {
		if (e.kind === 'local_job_updated') {
			this.#jobs.set(e.job.id, e.job);
			return;
		}
		if (e.kind !== 'transfer_updated') return;
		const t = e.transfer;
		this.#put(t);
		if (t.state === 'active') {
			const r = this.#meter.sample(t.id, t.bytes_done, this.now());
			if (r === null) this.#rates.delete(t.id);
			else this.#rates.set(t.id, r);
		} else {
			this.#meter.forget(t.id);
			this.#rates.delete(t.id);
		}
	}
}

export class EventsStore {
	items = $state<LogEvent[]>([]);
	/** Kind, peer and level are filtered by the core (T-808). */
	filter = $state<EventFilter>({ kind: null, peer_id: null, level: null });

	constructor(private backend: Backend) {}

	async load(): Promise<void> {
		const f = this.filter;
		this.items =
			f.kind || f.peer_id || f.level
				? await this.backend.filteredEvents(f, MAX_EVENTS)
				: await this.backend.events(MAX_EVENTS);
	}

	async setFilter(filter: EventFilter): Promise<void> {
		this.filter = filter;
		await this.load();
	}

	/** Writes every event matching the filter (not only loaded ones). */
	exportTo(dest: string, format: ExportFormat): Promise<number> {
		return this.backend.exportEvents(dest, format, $state.snapshot(this.filter));
	}

	#matches(e: LogEvent): boolean {
		const f = this.filter;
		return (
			(!f.kind || e.kind === f.kind) &&
			(!f.peer_id || e.peer_id === f.peer_id) &&
			(!f.level || e.level === f.level)
		);
	}

	handle(e: CoreEvent): void {
		if (e.kind === 'event_logged' && this.#matches(e.event))
			this.items = [e.event, ...this.items].slice(0, MAX_EVENTS);
	}
}

/** Network and storage health for empty and error states (T-814). */
export class HealthStore {
	status = $state<NetworkStatus | null>(null);

	constructor(private backend: Backend) {}

	discoveryFailed = $derived(this.status?.discovery.state === 'failed');
	/** Other copies of our identity on the network (T-1005). */
	conflicts = $derived(this.status?.identity_conflicts ?? []);

	handle(e: CoreEvent): void {
		if (e.kind !== 'identity_conflict') return;
		if (!this.status) {
			void this.load();
			return;
		}
		const known = this.status.identity_conflicts;
		if (!known.includes(e.address))
			this.status = { ...this.status, identity_conflicts: [...known, e.address] };
	}
	downloadsBlocked = $derived(this.status ? !this.status.downloads_writable : false);

	/** Re-reads the status; failures keep the last known one. */
	async load(): Promise<void> {
		try {
			this.status = await this.backend.networkStatus();
		} catch {
			// Older core or not running: no health info, no banners.
		}
	}
}

export interface Stores {
	backend: Backend;
	health: HealthStore;
	peers: PeersStore;
	chats: ChatStore;
	transfers: TransfersStore;
	events: EventsStore;
	outbox: Outbox;
	share: ShareInbox;
	start(): Promise<void>;
	stop(): void;
}

export function createStores(backend: Backend): Stores {
	const peers = new PeersStore(backend);
	const health = new HealthStore(backend);
	const chats = new ChatStore(backend);
	const transfers = new TransfersStore(backend);
	const events = new EventsStore(backend);
	const outbox = new Outbox(backend, transfers, chats);
	const share = new ShareInbox(backend, transfers, chats);
	let unsubscribe: (() => void) | undefined;
	let unshare: (() => void) | undefined;
	let stopped = false;
	return {
		backend,
		health,
		peers,
		chats,
		transfers,
		events,
		outbox,
		share,
		async start() {
			// Subscribe first so nothing between snapshot and listen is lost.
			const off = await backend.onCoreEvent((e) => {
				if (stopped) return;
				peers.handle(e);
				chats.handle(e);
				transfers.handle(e);
				events.handle(e);
				health.handle(e);
			});
			if (stopped) off();
			else unsubscribe = off;
			const takeShare = () => void share.take().catch(() => {});
			const offShare = await backend.onShare(takeShare);
			if (stopped) offShare();
			else unshare = offShare;
			await Promise.all([peers.load(), transfers.load(), events.load(), health.load()]);
			// A share that launched the app came before anyone listened.
			takeShare();
		},
		stop() {
			stopped = true;
			unsubscribe?.();
			unshare?.();
			peers.dispose();
			chats.dispose();
		}
	};
}
