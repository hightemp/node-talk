// What the Files section needs (T-1506): this device's folders, peers'
// shares, and moving files between them. The core inside Tauri; an
// in-memory file tree in tests and the browser demo.
import { ApiErrorException, call, commands } from '#lib/ipc/index.ts';
import type { ApiErrorKind, LocalRoot, RemoteShare, Transfer } from '#lib/ipc/bindings.ts';
import { makeTransfer } from '#lib/ipc/mock.ts';
import { isTauri } from '#lib/stores/app.ts';
import { joinLocal, type Entry, type Location, type Plan } from './location.ts';

/** Mock failures carry a kind, like the core's (T-1612). */
const apiError = (kind: ApiErrorKind, message: string) => new ApiErrorException({ kind, message });

export type { LocalRoot };
export type Conflict = 'fail' | 'replace' | 'keep_both';
/** How a pane shows its items: a list, or a grid with thumbnails. */
export type View = 'list' | 'grid';

export interface FilesApi {
	roots(): Promise<LocalRoot[]>;
	/** Everything in a folder (all pages), or a peer's shares. */
	list(loc: Location): Promise<Entry[]>;
	mkdir(loc: Location, name: string): Promise<void>;
	/** Renames `name` in `from`, or moves it into `to` (same place). */
	rename(from: Location, name: string, to: Location, newName: string): Promise<void>;
	remove(loc: Location, name: string): Promise<void>;
	/** Starts copying `e` from `from` into the folder `to`. */
	transfer(
		how: Exclude<Plan, 'rename' | 'local'>,
		from: Location,
		e: Entry,
		to: Location,
		conflict: Conflict
	): Promise<Transfer[]>;
	/** Copies or moves (`move`) `e` between two folders of this device;
	 * resolves with the job id once it started (T-1510). */
	localCopy(
		from: Location,
		e: Entry,
		to: Location,
		conflict: Conflict,
		move: boolean
	): Promise<string>;
	/** A thumbnail of a picture as a data URL; `null` if there is none
	 * (T-1509). Callers check [`wantsThumb`] first. */
	thumb(loc: Location, e: Entry): Promise<string | null>;
	/** Thumbnails are on (`files.thumbs`, the default). */
	thumbsOn(): Promise<boolean>;
	/** The remembered view of the left (0) or right (1) pane. */
	view(pane: 0 | 1): Promise<View>;
	setView(pane: 0 | 1, view: View): Promise<void>;
}

const sharePath = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

function where(loc: Location, name: string): string {
	if (loc.kind === 'local') return joinLocal(loc.path, name);
	if (loc.kind === 'share') return sharePath(loc.path, name);
	throw new Error('not a folder');
}

const kindOf = (k: string): Entry['kind'] => (k === 'file' || k === 'dir' ? k : 'other');

export const tauriFilesApi: FilesApi = {
	roots: () => commands.localRoots(),
	async list(loc) {
		if (loc.kind === 'local') {
			const got = await call(commands.localLs(loc.path));
			return got.map((e) => ({ ...e, kind: kindOf(e.kind) }));
		}
		if (loc.kind === 'peer') {
			const shares = await call(commands.remoteShares(loc.peer));
			return shares.map((s: RemoteShare) => ({
				name: s.name,
				kind: 'share' as const,
				size: 0,
				mtime: 0,
				share: s
			}));
		}
		const out: Entry[] = [];
		for (;;) {
			const page = await call(commands.remoteLs(loc.peer, loc.share, loc.path, out.length));
			out.push(...page.entries.map((e) => ({ ...e, kind: kindOf(e.kind) })));
			if (!page.more || !page.entries.length) return out;
		}
	},
	async mkdir(loc, name) {
		if (loc.kind === 'local') await call(commands.localMkdir(where(loc, name)));
		else if (loc.kind === 'share')
			await call(commands.remoteMkdir(loc.peer, loc.share, where(loc, name)));
	},
	async rename(from, name, to, newName) {
		if (from.kind === 'local' && to.kind === 'local')
			await call(commands.localRename(where(from, name), where(to, newName)));
		else if (from.kind === 'share' && to.kind === 'share')
			await call(
				commands.remoteRename(from.peer, from.share, where(from, name), where(to, newName))
			);
	},
	async remove(loc, name) {
		if (loc.kind === 'local') await call(commands.localDelete(where(loc, name)));
		else if (loc.kind === 'share')
			await call(commands.remoteDelete(loc.peer, loc.share, where(loc, name)));
	},
	transfer(how, from, e, to, conflict) {
		const dir = e.kind === 'dir';
		if (how === 'upload' && from.kind === 'local' && to.kind === 'share')
			return call(
				commands.remoteUpload(to.peer, to.share, to.path, where(from, e.name), conflict)
			);
		if (how === 'download' && from.kind === 'share' && to.kind === 'local')
			return call(
				commands.remoteDownload(
					from.peer,
					from.share,
					where(from, e.name),
					dir,
					to.path,
					conflict
				)
			);
		if (how === 'relay' && from.kind === 'share' && to.kind === 'share')
			return call(
				commands.remoteCopy(
					from.peer,
					from.share,
					where(from, e.name),
					dir,
					to.peer,
					to.share,
					to.path,
					conflict
				)
			);
		return Promise.reject(new Error('not possible here'));
	},
	async localCopy(from, e, to, conflict, move) {
		if (from.kind !== 'local' || to.kind !== 'local') throw new Error('not possible here');
		const job = await call(commands.localCopy(where(from, e.name), to.path, conflict, move));
		return job.id;
	},
	async thumb(loc, e) {
		try {
			if (loc.kind === 'local')
				return (await call(commands.localThumb(where(loc, e.name)))).data_url;
			if (loc.kind === 'share')
				return (await call(commands.remoteThumb(loc.peer, loc.share, where(loc, e.name))))
					.data_url;
		} catch {
			// Not a picture we can read, a peer without the cap: an icon.
		}
		return null;
	},
	async thumbsOn() {
		return (await call(commands.getSetting('files.thumbs')).catch(() => null)) !== '0';
	},
	async view(pane) {
		const v = await call(commands.getSetting(`ui.files_view.${pane}`)).catch(() => null);
		return v === 'grid' ? 'grid' : 'list';
	},
	async setView(pane, view) {
		await call(commands.setSetting(`ui.files_view.${pane}`, view));
	}
};

// ------------------------------------------------------------------ mock

/** A folder: names to files (content) or folders. */
export interface Tree {
	[name: string]: string | Tree;
}

export interface MockPeerShares {
	id: string;
	shares: { id: string; name: string; rights: string[]; files: Tree }[];
}

export interface MockFilesApi extends FilesApi {
	local: Tree;
	peers: MockPeerShares[];
	calls: string[];
	/** Views stored with `setView` (and the starting ones). */
	views: Partial<Record<0 | 1, View>>;
}

export interface MockFilesOptions {
	/** `files.thumbs` (default on). */
	thumbs?: boolean;
	views?: Partial<Record<0 | 1, View>>;
}

/**
 * In-memory files: `local` is this device under `/` (Linux-like paths),
 * `peers` their shares. Transfers copy at once and report `done`.
 */
export function createMockFilesApi(
	local: Tree,
	peers: MockPeerShares[] = [],
	roots: LocalRoot[] = [
		{ kind: 'home', name: '', path: '/home/me' },
		{ kind: 'root', name: '', path: '/' }
	],
	opts: MockFilesOptions = {}
): MockFilesApi {
	const api: MockFilesApi = {
		local,
		peers,
		calls: [],
		views: { ...opts.views },
		thumb: (loc, e) => {
			api.calls.push(`thumb ${e.name}`);
			const hue = [...e.name].reduce((h, c) => h + c.charCodeAt(0), 0) % 360;
			return Promise.resolve(
				folder(loc)
					? `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3"><rect width="4" height="3" fill="hsl(${hue} 60% 60%)"/></svg>`)}`
					: null
			);
		},
		localCopy: (from, e, to, conflict, move) => {
			api.calls.push(`local ${e.name} ${conflict} ${move ? 'move' : 'copy'}`);
			const a = folder(from);
			const b = folder(to);
			if (!a || !b || !(e.name in a))
				return Promise.reject(apiError('not_found', 'not found'));
			let name = e.name;
			if (name in b) {
				if (conflict === 'fail')
					return Promise.reject(apiError('exists', 'the peer answered: Exists'));
				if (conflict === 'keep_both') name = `${name} (1)`;
			}
			b[name] = structuredClone(a[e.name]);
			if (move) delete a[e.name];
			return Promise.resolve(`job-${api.calls.length}`);
		},
		thumbsOn: () => Promise.resolve(opts.thumbs ?? true),
		view: (pane) => Promise.resolve(api.views[pane] ?? 'list'),
		setView: (pane, view) => {
			api.views[pane] = view;
			return Promise.resolve();
		},
		roots: () => Promise.resolve(roots),
		list: (loc) => {
			if (loc.kind === 'peer') {
				const p = peers.find((x) => x.id === loc.peer);
				return Promise.resolve(
					(p?.shares ?? []).map((s) => ({
						name: s.name,
						kind: 'share' as const,
						size: 0,
						mtime: 0,
						share: { id: s.id, name: s.name, rights: s.rights }
					}))
				);
			}
			const dir = folder(loc);
			if (!dir) return Promise.reject(apiError('not_found', 'not found'));
			return Promise.resolve(
				Object.entries(dir).map(([name, v]) => ({
					name,
					kind: typeof v === 'string' ? ('file' as const) : ('dir' as const),
					size: typeof v === 'string' ? v.length : 0,
					mtime: 1_736_900_000
				}))
			);
		},
		mkdir: (loc, name) => {
			api.calls.push(`mkdir ${name}`);
			const dir = folder(loc);
			if (!dir) return Promise.reject(apiError('not_found', 'not found'));
			if (name in dir) return Promise.reject(apiError('exists', 'the peer answered: Exists'));
			dir[name] = {};
			return Promise.resolve();
		},
		rename: (from, name, to, newName) => {
			api.calls.push(`rename ${name} -> ${newName}`);
			const a = folder(from);
			const b = folder(to);
			if (!a || !b || !(name in a)) return Promise.reject(apiError('not_found', 'not found'));
			if (newName in b)
				return Promise.reject(apiError('exists', 'the peer answered: Exists'));
			b[newName] = a[name];
			delete a[name];
			return Promise.resolve();
		},
		remove: (loc, name) => {
			api.calls.push(`remove ${name}`);
			const dir = folder(loc);
			if (!dir || !(name in dir)) return Promise.reject(apiError('not_found', 'not found'));
			delete dir[name];
			return Promise.resolve();
		},
		transfer: (how, from, e, to, conflict) => {
			api.calls.push(`${how} ${e.name} ${conflict}`);
			const a = folder(from);
			const b = folder(to);
			if (!a || !b || !(e.name in a))
				return Promise.reject(apiError('not_found', 'not found'));
			let name = e.name;
			if (name in b) {
				if (conflict === 'fail')
					return Promise.reject(apiError('exists', 'the peer answered: Exists'));
				if (conflict === 'keep_both') name = `${name} (1)`;
			}
			b[name] = structuredClone(a[e.name]);
			return Promise.resolve([
				makeTransfer({ id: `x-${api.calls.length}`, file_name: name, state: 'done' })
			]);
		}
	};

	function folder(loc: Location): Tree | null {
		let parts: string[];
		let node: Tree | undefined;
		if (loc.kind === 'local') {
			node = local;
			parts = loc.path.split('/').filter(Boolean);
		} else if (loc.kind === 'share') {
			node = peers
				.find((p) => p.id === loc.peer)
				?.shares.find((s) => s.id === loc.share)?.files;
			parts = loc.path.split('/').filter(Boolean);
		} else return null;
		for (const p of parts) {
			const next: string | Tree | undefined = node?.[p];
			if (!next || typeof next === 'string') return null;
			node = next;
		}
		return node ?? null;
	}

	return api;
}

let demo: MockFilesApi | undefined;

/** The core inside Tauri; a small in-memory tree in the browser demo. */
export function appFilesApi(): FilesApi {
	return isTauri()
		? tauriFilesApi
		: (demo ??= createMockFilesApi(
				{ home: { me: { Documents: { 'notes.txt': 'notes' }, 'photo.jpg': 'jpeg' } } },
				[
					{
						id: 'b',
						shares: [
							{
								id: 'demo-share',
								name: 'Team files',
								rights: ['list', 'download', 'upload', 'rename', 'delete'],
								files: { 'plan.md': '# Plan', Designs: { 'logo.svg': '<svg/>' } }
							}
						]
					}
				]
			));
}
