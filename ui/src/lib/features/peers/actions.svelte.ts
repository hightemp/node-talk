// Peer actions shared by the peer list and the chat header (T-801, T-803).
// Dialog state lives here; <PeerDialogs> renders it.
import type { PeerView } from '#lib/ipc/backend.ts';
import type { PeersStore } from '#lib/stores/index.svelte.ts';
import { copyText } from '#lib/shell/clipboard.ts';
import { toasts } from '#lib/ui/toast.svelte.ts';
import { shownName, type PeerActions } from './peers.ts';

export class PeerDialogState {
	renaming = $state<PeerView | null>(null);
	renameValue = $state('');
	removing = $state<PeerView | null>(null);
}

const fail = (e: unknown) =>
	toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

export function createPeerActions(peers: PeersStore, dialogs: PeerDialogState): PeerActions {
	return {
		rename: (p) => {
			dialogs.renameValue = shownName(p);
			dialogs.renaming = p;
		},
		setPinned: (p, pinned) => void peers.setFlags(p.id, { pinned }).catch(fail),
		setMuted: (p, muted) => void peers.setFlags(p.id, { muted }).catch(fail),
		copySafetyCode: (p) =>
			void (async () => {
				const code = await peers.safetyCode(p.id);
				if (code) await copyText(code);
			})().catch(fail),
		setTrust: (p, trust) => void peers.setTrust(p.id, trust).catch(fail),
		remove: (p) => (dialogs.removing = p)
	};
}

export function saveRename(peers: PeersStore, dialogs: PeerDialogState): void {
	const p = dialogs.renaming;
	if (!p) return;
	const name = dialogs.renameValue.trim();
	dialogs.renaming = null;
	// Empty or the peer's own nick: fall back to the nick.
	void peers.rename(p.id, name && name !== p.nickname ? name : null).catch(fail);
}

export function confirmRemove(peers: PeersStore, dialogs: PeerDialogState): void {
	const p = dialogs.removing;
	dialogs.removing = null;
	if (p) void peers.remove(p.id).catch(fail);
}
