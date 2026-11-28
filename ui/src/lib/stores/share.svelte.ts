// Shares from other apps (T-1105, Android). The core side keeps the last
// share until taken; this holds it while the user picks a peer.
import type { Backend, LocalFile } from '#lib/ipc/backend.ts';
import type { ChatStore, TransfersStore } from './index.svelte.ts';

export interface Shared {
	text: string;
	files: LocalFile[];
	/** Shared documents that could not be read (revoked, gone). */
	missing: number;
}

export class ShareInbox {
	pending = $state<Shared | null>(null);

	constructor(
		private backend: Backend,
		private transfers: TransfersStore,
		private chats: ChatStore
	) {}

	/** Takes the waiting share, if any; a new share replaces the old one. */
	async take(): Promise<boolean> {
		const share = await this.backend.takeShare();
		if (!share) return false;
		const files = share.uris.length ? await this.backend.localFiles(share.uris) : [];
		const text = share.text?.trim() ?? '';
		const missing = Math.max(0, share.uris.length - files.length);
		if (!files.length && !text && !missing) return false;
		this.pending = { text, files, missing };
		return true;
	}

	dismiss(): void {
		this.pending = null;
	}

	/** Offers every file, then sends the text, like the pre-send preview. */
	async send(peerId: string, text: string): Promise<void> {
		const files = this.pending?.files ?? [];
		this.pending = null;
		for (const f of files) await this.transfers.send(peerId, f.path);
		const body = text.trim();
		if (body) await this.chats.send(peerId, body);
	}
}
