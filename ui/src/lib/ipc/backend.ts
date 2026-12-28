// What the stores need from the core. `tauriBackend` talks to Rust;
// `createMockBackend` (mock.ts) is an in-memory stand-in for tests and for
// running the UI in a browser without Tauri.
import { convertFileSrc } from '@tauri-apps/api/core';
import { call, commands, events } from './index.ts';
import type {
	CoreEvent_Serialize,
	Draft_Serialize,
	EventFilter,
	Event_Serialize,
	ExportFormat,
	IdentityInfo,
	IncomingShare_Serialize,
	LocalFile,
	LocalJob_Serialize,
	Message_Serialize,
	NetworkStatus,
	PeerView_Serialize,
	Transfer_Serialize,
	Trust,
	UnreadCount
} from './bindings.ts';

export type PeerView = PeerView_Serialize;
export type Message = Message_Serialize;
export type Transfer = Transfer_Serialize;
export type LocalJob = LocalJob_Serialize;
export type LogEvent = Event_Serialize;
export type CoreEvent = CoreEvent_Serialize;
export type Draft = Draft_Serialize;
export type IncomingShare = IncomingShare_Serialize;
export type { IdentityInfo, LocalFile, NetworkStatus, Trust, UnreadCount };

export interface Backend {
	identity(): Promise<IdentityInfo>;
	peers(): Promise<PeerView[]>;
	unreadCounts(): Promise<UnreadCount[]>;
	setTrust(peerId: string, trust: Trust): Promise<void>;
	renamePeer(peerId: string, name: string | null): Promise<void>;
	setPeerFlags(peerId: string, pinned: boolean, muted: boolean): Promise<void>;
	/** Allows unencrypted sessions with a peer known with a key (FR-I7). */
	setAllowDowngrade(peerId: string, allow: boolean): Promise<void>;
	removePeer(peerId: string): Promise<void>;
	peerSafetyCode(peerId: string): Promise<string | null>;
	connectManual(address: string): Promise<PeerView>;
	messages(peerId: string, before: string | null, limit: number): Promise<Message[]>;
	/** Full-text search in one chat or all (`null`), newest first. */
	search(peerId: string | null, query: string, limit: number): Promise<Message[]>;
	/** `replyTo`: answer that message (T-905). */
	sendText(peerId: string, body: string, replyTo?: string | null): Promise<Message>;
	markRead(peerId: string, msgId: string): Promise<void>;
	/** Your own text message (T-906). */
	editMessage(msgId: string, body: string): Promise<Message>;
	/** Adds or removes your reaction (T-907). */
	react(msgId: string, emoji: string, add: boolean): Promise<Message>;
	/** For this device, or (own messages) for everyone. */
	deleteMessage(msgId: string, everyone: boolean): Promise<void>;
	draft(peerId: string): Promise<Draft | null>;
	saveDraft(peerId: string, body: string, replyTo: string | null): Promise<void>;
	setTyping(peerId: string, active: boolean): Promise<void>;
	cancelQueued(msgId: string): Promise<boolean>;
	activeTransfers(): Promise<Transfer[]>;
	sendFile(peerId: string, path: string): Promise<Transfer>;
	acceptFile(id: string, dir: string | null): Promise<Transfer>;
	rejectFile(id: string): Promise<void>;
	pauseTransfer(id: string): Promise<void>;
	resumeTransfer(id: string): Promise<void>;
	cancelTransfer(id: string): Promise<void>;
	peerTransfers(peerId: string): Promise<Transfer[]>;
	recentTransfers(limit: number): Promise<Transfer[]>;
	/** Hides finished transfers from the screen (all when `ids` is null). */
	clearTransfers(ids: string[] | null): Promise<number>;
	/** Copies between folders of this device, this session (T-1510). */
	localJobs(): Promise<LocalJob[]>;
	cancelLocalJob(id: string): Promise<void>;
	openTransfer(id: string): Promise<void>;
	/** Thumbnail as a data URL, or null (T-909). */
	transferThumb(id: string): Promise<string | null>;
	/** URL of a finished picture for the image viewer. */
	transferImage(id: string): Promise<string>;
	revealTransfer(id: string): Promise<void>;
	saveTransferAs(id: string, dest: string): Promise<void>;
	/** Writes pasted data to a file to send; resolves to its path. */
	stageFile(name: string, data: Uint8Array): Promise<string>;
	localFiles(paths: string[]): Promise<LocalFile[]>;
	/** Discovery, port, own addresses, downloads folder health (T-814). */
	networkStatus(): Promise<NetworkStatus>;
	events(limit: number): Promise<LogEvent[]>;
	filteredEvents(filter: EventFilter, limit: number): Promise<LogEvent[]>;
	/** Writes matching events to `dest`; resolves to how many. */
	exportEvents(dest: string, format: ExportFormat, filter: EventFilter): Promise<number>;
	/** Subscribes to core events; resolves to an unsubscribe function. */
	onCoreEvent(cb: (event: CoreEvent) => void): Promise<() => void>;
	/** Takes what another app shared (Android, T-1105), or null. */
	takeShare(): Promise<IncomingShare | null>;
	/** Called when something is shared; resolves to an unsubscribe function. */
	onShare(cb: () => void): Promise<() => void>;
}

const ok = async (p: Promise<unknown>) => {
	await p;
};

export const tauriBackend: Backend = {
	identity: () => commands.identity(),
	peers: () => call(commands.peers()),
	unreadCounts: () => call(commands.unreadCounts()),
	setTrust: (id, trust) => ok(call(commands.setTrust(id, trust))),
	renamePeer: (id, name) => ok(call(commands.renamePeer(id, name))),
	setPeerFlags: (id, pinned, muted) => ok(call(commands.setPeerFlags(id, pinned, muted))),
	setAllowDowngrade: (id, allow) => ok(call(commands.setAllowDowngrade(id, allow))),
	removePeer: (id) => ok(call(commands.removePeer(id))),
	peerSafetyCode: (id) => call(commands.peerSafetyCode(id)),
	connectManual: (address) => call(commands.connectManual(address)),
	messages: (id, before, limit) => call(commands.messages(id, before, limit)),
	search: (id, query, limit) => call(commands.search(id, query, limit)),
	sendText: (id, body, replyTo) => call(commands.sendText(id, body, replyTo ?? null)),
	markRead: (id, msg) => ok(call(commands.markRead(id, msg))),
	editMessage: (msg, body) => call(commands.editMessage(msg, body)),
	deleteMessage: (msg, everyone) => ok(call(commands.deleteMessage(msg, everyone))),
	react: (msg, emoji, add) => call(commands.react(msg, emoji, add)),
	draft: (id) => call(commands.draft(id)),
	saveDraft: (id, body, reply) => ok(call(commands.saveDraft(id, body, reply))),
	setTyping: (id, active) => ok(call(commands.setTyping(id, active))),
	cancelQueued: (msg) => call(commands.cancelQueued(msg)),
	activeTransfers: () => call(commands.activeTransfers()),
	sendFile: (id, path) => call(commands.sendFile(id, path)),
	acceptFile: (id, dir) => call(commands.acceptFile(id, dir)),
	rejectFile: (id) => ok(call(commands.rejectFile(id))),
	pauseTransfer: (id) => ok(call(commands.pauseTransfer(id))),
	resumeTransfer: (id) => ok(call(commands.resumeTransfer(id))),
	cancelTransfer: (id) => ok(call(commands.cancelTransfer(id))),
	peerTransfers: (id) => call(commands.peerTransfers(id)),
	recentTransfers: (limit) => call(commands.recentTransfers(limit)),
	clearTransfers: (ids) => call(commands.clearTransfers(ids)),
	localJobs: () => commands.localJobs(),
	cancelLocalJob: (id) => ok(call(commands.cancelLocalJob(id))),
	openTransfer: (id) => ok(call(commands.openTransfer(id))),
	transferThumb: async (id) => {
		const b64 = await call(commands.transferThumb(id));
		return b64 ? `data:image/jpeg;base64,${b64}` : null;
	},
	transferImage: async (id) => convertFileSrc(await call(commands.transferImage(id))),
	revealTransfer: (id) => ok(call(commands.revealTransfer(id))),
	saveTransferAs: (id, dest) => ok(call(commands.saveTransferAs(id, dest))),
	stageFile: (name, data) => call(commands.stageFile(name, Array.from(data))),
	localFiles: (paths) => call(commands.localFiles(paths)),
	networkStatus: () => call(commands.networkStatus()),
	events: (limit) => call(commands.events(limit)),
	filteredEvents: (filter, limit) => call(commands.filteredEvents(filter, limit)),
	exportEvents: (dest, format, filter) => call(commands.exportEvents(dest, format, filter)),
	onCoreEvent: (cb) => events.coreEventPayload.listen((e) => cb(e.payload)),
	takeShare: () => call(commands.takeShare()),
	onShare: (cb) => events.shareReceived.listen(() => cb())
};
