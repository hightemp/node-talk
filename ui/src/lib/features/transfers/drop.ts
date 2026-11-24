// Where dropped files would go (T-806).
import type { PeerView } from '#lib/ipc/backend.ts';

export type DropTarget = { kind: 'none' } | { kind: 'locked' | 'ok'; name: string };

/** Files go to the open chat, and only to a trusted peer. */
export function dropTarget(peer: PeerView | undefined): DropTarget {
	if (!peer) return { kind: 'none' };
	const name = peer.display_name || peer.nickname;
	return { kind: peer.trust === 'trusted' ? 'ok' : 'locked', name };
}

/** Native drops carry paths; browser drops carry file data. */
export type Dropped = { paths: string[] } | { files: File[] };

export const hasFiles = (dt: DataTransfer | null): boolean =>
	!!dt && [...dt.types].includes('Files');
