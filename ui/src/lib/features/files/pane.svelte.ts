// One pane of the Files section (T-1506): where it is, what it lists,
// what is selected and how it is sorted.
import { SvelteSet } from 'svelte/reactivity';
import type { FilesApi, View } from './api.ts';
import { fileError } from './errors.ts';
import { ThumbLoader } from './thumbs.ts';
import { child, parent, sortEntries, type Entry, type Location, type SortKey } from './location.ts';

/** Where each pane was, kept by the shell while Files is closed (T-1614). */
export type PaneMemory = ({ loc: Location; source: string } | undefined)[];

export class PaneState {
	loc = $state<Location | null>(null);
	/** What the location picker shows: `local:<root path>` or `peer:<id>`. */
	source = $state('');
	entries = $state<Entry[]>([]);
	loading = $state(false);
	error = $state<string | null>(null);
	/** Names of the selected entries. */
	selected = new SvelteSet<string>();
	/** The entry with keyboard focus. */
	cursor = $state<string | null>(null);
	sortKey = $state<SortKey>('name');
	sortDir = $state<1 | -1>(1);
	view = $state<View>('list');
	/** Thumbnails of this location's pictures (T-1509). */
	readonly thumbs = new ThumbLoader(4);

	sorted = $derived(sortEntries(this.entries, this.sortKey, this.sortDir));

	#generation = 0;

	constructor(private api: FilesApi) {}

	async go(loc: Location, source?: string): Promise<void> {
		this.loc = loc;
		this.thumbs.clear();
		if (source !== undefined) this.source = source;
		this.selected.clear();
		this.cursor = null;
		await this.load();
	}

	/** Reloads the listing; a newer load wins over a slower older one. */
	async load(): Promise<void> {
		const loc = this.loc;
		if (!loc) return;
		const gen = ++this.#generation;
		this.loading = true;
		this.error = null;
		try {
			const got = await this.api.list(loc);
			if (gen !== this.#generation) return;
			this.entries = got;
			for (const name of [...this.selected]) {
				if (!got.some((e) => e.name === name)) this.selected.delete(name);
			}
		} catch (e) {
			if (gen !== this.#generation) return;
			this.entries = [];
			this.error = fileError(e);
		} finally {
			if (gen === this.#generation) this.loading = false;
		}
	}

	entry(name: string | null): Entry | undefined {
		return name === null ? undefined : this.entries.find((e) => e.name === name);
	}

	/** The selection, or the entry under the cursor when nothing is. */
	picked(): Entry[] {
		if (this.selected.size) return this.sorted.filter((e) => this.selected.has(e.name));
		const e = this.entry(this.cursor);
		return e ? [e] : [];
	}

	async open(e: Entry): Promise<boolean> {
		const next = this.loc && child(this.loc, e);
		if (!next) return false;
		await this.go(next);
		return true;
	}

	async up(): Promise<void> {
		const next = this.loc && parent(this.loc);
		if (next) await this.go(next);
	}

	/** Click: select one; with Ctrl/⌘ toggle; with Shift extend. */
	click(name: string, mods: { toggle?: boolean; range?: boolean } = {}): void {
		if (mods.range && this.cursor) {
			const names = this.sorted.map((e) => e.name);
			const [a, b] = [names.indexOf(this.cursor), names.indexOf(name)].sort((x, y) => x - y);
			for (const n of names.slice(a, b + 1)) this.selected.add(n);
		} else if (mods.toggle) {
			if (this.selected.has(name)) this.selected.delete(name);
			else this.selected.add(name);
		} else {
			this.selected.clear();
			this.selected.add(name);
		}
		this.cursor = name;
	}

	/** Moves the cursor by `delta` rows (keyboard). */
	step(delta: number): void {
		const names = this.sorted.map((e) => e.name);
		if (!names.length) return;
		const at = this.cursor === null ? -1 : names.indexOf(this.cursor);
		const next = names[Math.max(0, Math.min(names.length - 1, at + delta))];
		this.cursor = next;
		this.selected.clear();
		this.selected.add(next);
	}

	/** A thumbnail for a tile, asked once per file version. */
	thumb(e: Entry): Promise<string | null> {
		const loc = this.loc;
		if (!loc) return Promise.resolve(null);
		return this.thumbs.request(thumbKey(e), () => this.api.thumb(loc, e));
	}

	sortBy(key: SortKey): void {
		if (this.sortKey === key) this.sortDir = this.sortDir === 1 ? -1 : 1;
		else {
			this.sortKey = key;
			this.sortDir = 1;
		}
	}
}

/** Same name, size and date: the same picture. */
export const thumbKey = (e: Entry) => `${e.name}\u0000${e.size}\u0000${e.mtime}`;
