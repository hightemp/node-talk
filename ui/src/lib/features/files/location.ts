// Where a pane of the Files section is (T-1506, PRD FR-SH4): a folder of
// this device, a peer (its shares as folders), or a folder in a peer's
// share. Pure helpers: paths, breadcrumbs, sorting, and what copying or
// moving between two panes means.
import type { RemoteShare } from '#lib/ipc/bindings.ts';

export type Location =
	| { kind: 'local'; path: string }
	| { kind: 'peer'; peer: string; peerName: string }
	| {
			kind: 'share';
			peer: string;
			peerName: string;
			share: string;
			shareName: string;
			/** Our rights there (`list`, `download`, `upload`, …). */
			rights: string[];
			/** `/`-separated, `''` = the share's root. */
			path: string;
	  };

export interface Entry {
	name: string;
	/** `share` only in a peer's list of shares. */
	kind: 'file' | 'dir' | 'share' | 'other';
	size: number;
	mtime: number;
	share?: RemoteShare;
}

const sepOf = (path: string) => (path.includes('\\') && !path.startsWith('/') ? '\\' : '/');

export function joinLocal(dir: string, name: string): string {
	const sep = sepOf(dir);
	return dir.endsWith(sep) ? dir + name : `${dir}${sep}${name}`;
}

const joinShare = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

/** The folder (or share) an entry opens. */
export function child(loc: Location, e: Entry): Location | null {
	switch (loc.kind) {
		case 'local':
			return e.kind === 'dir' ? { kind: 'local', path: joinLocal(loc.path, e.name) } : null;
		case 'peer':
			return e.share
				? {
						kind: 'share',
						peer: loc.peer,
						peerName: loc.peerName,
						share: e.share.id,
						shareName: e.share.name,
						rights: e.share.rights,
						path: ''
					}
				: null;
		case 'share':
			return e.kind === 'dir' ? { ...loc, path: joinShare(loc.path, e.name) } : null;
	}
}

export function parent(loc: Location): Location | null {
	switch (loc.kind) {
		case 'local': {
			const sep = sepOf(loc.path);
			const trimmed = loc.path.endsWith(sep) ? loc.path.slice(0, -1) : loc.path;
			const cut = trimmed.lastIndexOf(sep);
			if (cut < 0 || trimmed === '' || /^[A-Za-z]:$/.test(trimmed)) return null;
			const up = trimmed.slice(0, cut);
			// `/` and `C:\` keep their separator.
			return { kind: 'local', path: up === '' || /^[A-Za-z]:$/.test(up) ? up + sep : up };
		}
		case 'peer':
			return null;
		case 'share':
			if (!loc.path) return { kind: 'peer', peer: loc.peer, peerName: loc.peerName };
			return { ...loc, path: loc.path.split('/').slice(0, -1).join('/') };
	}
}

export interface Crumb {
	label: string;
	to: Location;
}

export function crumbs(loc: Location): Crumb[] {
	if (loc.kind === 'local') {
		const sep = sepOf(loc.path);
		const parts = loc.path.split(sep).filter(Boolean);
		const out: Crumb[] = [];
		let path = sep === '/' ? '/' : '';
		if (sep === '/') out.push({ label: '/', to: { kind: 'local', path: '/' } });
		for (const p of parts) {
			path = path === '' ? `${p}${sep}` : joinLocal(path, p);
			out.push({ label: p, to: { kind: 'local', path } });
		}
		return out;
	}
	const peer: Crumb = {
		label: loc.peerName,
		to: { kind: 'peer', peer: loc.peer, peerName: loc.peerName }
	};
	if (loc.kind === 'peer') return [peer];
	const out: Crumb[] = [peer, { label: loc.shareName, to: { ...loc, path: '' } }];
	let path = '';
	for (const p of loc.path.split('/').filter(Boolean)) {
		path = joinShare(path, p);
		out.push({ label: p, to: { ...loc, path } });
	}
	return out;
}

export type SortKey = 'name' | 'size' | 'mtime';

/** Folders (and shares) first, then by `key`; `dir` 1 = ascending. */
export function sortEntries(list: Entry[], key: SortKey, dir: 1 | -1): Entry[] {
	const folder = (e: Entry) => (e.kind === 'dir' || e.kind === 'share' ? 0 : 1);
	return [...list].sort((a, b) => {
		const f = folder(a) - folder(b);
		if (f) return f;
		const v =
			key === 'name'
				? a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })
				: key === 'size'
					? a.size - b.size
					: a.mtime - b.mtime;
		return v * dir || a.name.localeCompare(b.name);
	});
}

const has = (loc: Location, right: string) =>
	loc.kind === 'local' || (loc.kind === 'share' && loc.rights.includes(right));

export type Plan = 'upload' | 'download' | 'relay' | 'rename' | 'local';

/**
 * How items of `from` get into `to`: upload, download, a relay between
 * two peers, or a rename (a move within one place). `null`: not possible
 * here (no rights, a peer's list of shares, a copy on this device).
 */
export function plan(from: Location, to: Location, mode: 'copy' | 'move'): Plan | null {
	if (from.kind === 'peer' || to.kind === 'peer') return null;
	const sameShare =
		from.kind === 'share' &&
		to.kind === 'share' &&
		from.peer === to.peer &&
		from.share === to.share;
	// Two folders of this device: a job in the core (T-1510); moving into
	// the folder it is in does nothing.
	if (from.kind === 'local' && to.kind === 'local')
		return mode === 'move' && from.path === to.path ? null : 'local';
	if (mode === 'move' && sameShare) return has(from, 'rename') ? 'rename' : null;
	if (!has(to, 'upload')) return null;
	if (from.kind === 'share' && !has(from, 'download')) return null;
	if (mode === 'move' && !has(from, 'delete')) return null;
	if (from.kind === 'local') return 'upload';
	return to.kind === 'local' ? 'download' : 'relay';
}

/** Kinds of pictures the core makes thumbnails of (`thumbs::IMAGE_EXT`). */
const PICTURES = ['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'jfif'];

/**
 * Whether a tile asks for a thumbnail (T-1509): pictures only, and in a
 * peer's share only with the download right (a thumbnail shows the
 * picture; the owner refuses otherwise).
 */
export function wantsThumb(loc: Location, e: Entry): boolean {
	if (e.kind !== 'file') return false;
	const dot = e.name.lastIndexOf('.');
	if (dot <= 0 || !PICTURES.includes(e.name.slice(dot + 1).toLowerCase())) return false;
	if (loc.kind === 'share') return loc.rights.includes('download');
	return loc.kind === 'local';
}
