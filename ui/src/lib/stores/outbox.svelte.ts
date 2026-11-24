// Files picked, dropped or pasted, waiting in the pre-send preview (T-806).
// One selection at a time, for one chat. Protocol v1 has no caption in the
// file offer, so the caption follows the files as a text message.
import type { Backend, LocalFile } from '#lib/ipc/backend.ts';
import type { ChatStore, TransfersStore } from './index.svelte.ts';

/** Name for clipboard data that comes without one. */
const PASTED_NAME = 'pasted';

export class Outbox {
	peerId = $state<string | null>(null);
	files = $state<LocalFile[]>([]);
	caption = $state('');

	constructor(
		private backend: Backend,
		private transfers: TransfersStore,
		private chats: ChatStore
	) {}

	/** Adds files for a chat; returns how many of `paths` are real files. */
	async stage(peerId: string, paths: string[]): Promise<number> {
		const info = paths.length ? await this.backend.localFiles(paths) : [];
		if (!info.length) return 0;
		if (this.peerId !== peerId) this.clear();
		this.peerId = peerId;
		const known = this.files.map((f) => f.path);
		this.files = [...this.files, ...info.filter((f) => !known.includes(f.path))];
		return info.length;
	}

	/** Saves clipboard files (no paths in a webview) and stages them. */
	async stagePasted(peerId: string, files: File[]): Promise<number> {
		const paths: string[] = [];
		for (const f of files) {
			const data = new Uint8Array(await f.arrayBuffer());
			paths.push(await this.backend.stageFile(f.name || PASTED_NAME, data));
		}
		return this.stage(peerId, paths);
	}

	remove(path: string): void {
		this.files = this.files.filter((f) => f.path !== path);
		if (!this.files.length) this.clear();
	}

	clear(): void {
		this.peerId = null;
		this.files = [];
		this.caption = '';
	}

	/** Offers every file, then sends the caption, and clears the preview. */
	async send(): Promise<void> {
		const peerId = this.peerId;
		if (!peerId) return;
		const files = this.files;
		const caption = this.caption.trim();
		this.clear();
		for (const f of files) await this.transfers.send(peerId, f.path);
		if (caption) await this.chats.send(peerId, caption);
	}
}
