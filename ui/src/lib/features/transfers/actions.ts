// What the file card buttons do (T-805). Native pickers are injected so
// tests and the browser demo can stand in for the dialog plugin.
import { t } from '#lib/i18n/index.ts';
import { detectPlatform } from '#lib/ui/util.ts';
import type { PeerView, Transfer } from '#lib/ipc/backend.ts';
import type { TransfersStore } from '#lib/stores/index.svelte.ts';
import { toasts } from '#lib/ui/index.ts';
import type { FileAction } from './progress.ts';

export interface FilePickers {
	/** A folder to download into; null when cancelled. */
	pickFolder?: () => Promise<string | null>;
	/** A destination path for "save as"; null when cancelled. */
	pickSavePath?: (suggested: string) => Promise<string | null>;
	/** A NodeTalk 0.1.x database to import (T-1002); null when cancelled. */
	pickDatabase?: () => Promise<string | null>;
	/** An offline update package, `.ntupdate` (T-1209). */
	pickUpdatePackage?: () => Promise<string | null>;
}

/** The dialog plugin's folder and save pickers (inside Tauri only). */
export async function nativePickers(): Promise<FilePickers> {
	const { open, save } = await import('@tauri-apps/plugin-dialog');
	return {
		pickFolder: async () => {
			const picked = await open({ directory: true, multiple: false });
			return typeof picked === 'string' ? picked : null;
		},
		pickSavePath: (suggested) => save({ defaultPath: suggested }),
		pickDatabase: async () => {
			const picked = await open({
				multiple: false,
				filters: [{ name: t('import.file_filter'), extensions: ['sqlite', 'db'] }]
			});
			return typeof picked === 'string' ? picked : null;
		},
		pickUpdatePackage: async () => {
			// Android pickers know no .ntupdate type: no filter there.
			const android = detectPlatform() === 'android';
			const picked = await open({
				multiple: false,
				filters: android
					? []
					: [{ name: t('updates.file_filter'), extensions: ['ntupdate'] }]
			});
			return typeof picked === 'string' ? picked : null;
		}
	};
}

/** Pickers for a view: the given ones, else native ones inside Tauri. */
export function withNativePickers(
	given: FilePickers,
	tauri: boolean,
	android = detectPlatform() === 'android'
): FilePickers {
	if (!tauri) return given;
	const native = nativePickers();
	return {
		// Android folders are content trees the core cannot write (T-1104).
		pickFolder: android
			? given.pickFolder
			: (given.pickFolder ?? (async () => (await native).pickFolder?.() ?? null)),
		pickSavePath:
			given.pickSavePath ?? (async (name) => (await native).pickSavePath?.(name) ?? null),
		pickDatabase: given.pickDatabase ?? (async () => (await native).pickDatabase?.() ?? null),
		pickUpdatePackage:
			given.pickUpdatePackage ?? (async () => (await native).pickUpdatePackage?.() ?? null)
	};
}

export type RunFileAction = (t: Transfer, action: FileAction) => Promise<void>;

export function createFileActions(
	store: TransfersStore,
	pickers: FilePickers = {},
	/** Looks up the peer of a transfer (v1 hints, T-1004). */
	peerOf?: (id: string) => PeerView | undefined
): RunFileAction {
	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	return async (tr, action) => {
		try {
			switch (action) {
				case 'accept':
					return await store.accept(tr.id);
				case 'accept_to': {
					const dir = await pickers.pickFolder?.();
					if (dir) await store.accept(tr.id, dir);
					return;
				}
				case 'reject':
					return await store.reject(tr.id);
				case 'pause':
					return await store.pause(tr.id);
				case 'resume':
					return await store.resume(tr.id);
				case 'cancel': {
					await store.cancel(tr.id);
					// 0.1.x ignores a sender-side cancel and keeps waiting (T-510).
					const peer = peerOf?.(tr.peer_id);
					if (tr.direction === 'outgoing' && peer && peer.proto_max < 2) {
						toasts.push({
							message: t('files.cancel_v1', {
								name: peer.display_name || peer.nickname
							})
						});
					}
					return;
				}
				case 'open':
					return await store.open(tr.id);
				case 'reveal':
					return await store.reveal(tr.id);
				case 'save_as': {
					const dest = await pickers.pickSavePath?.(tr.file_name);
					if (!dest) return;
					await store.saveAs(tr.id, dest);
					toasts.push({ message: t('files.saved'), kind: 'success' });
					return;
				}
			}
		} catch (e) {
			fail(e);
		}
	};
}

/** Labels and icons of the actions, shared by the card and menus. */
export const FILE_ACTION_UI = {
	accept: { label: 'files.accept', icon: 'download' },
	accept_to: { label: 'files.accept_to', icon: 'folder' },
	reject: { label: 'files.reject', icon: 'close' },
	pause: { label: 'files.pause', icon: 'pause' },
	resume: { label: 'files.resume', icon: 'resume' },
	cancel: { label: 'files.cancel', icon: 'close' },
	open: { label: 'files.open', icon: 'external-link' },
	reveal: { label: 'files.reveal', icon: 'folder-open' },
	save_as: { label: 'files.save_as', icon: 'download' }
} as const;
