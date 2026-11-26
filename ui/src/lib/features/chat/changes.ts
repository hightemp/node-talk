// Editing and deleting for everyone (T-906): which messages qualify and,
// when the peer cannot take the change now, why (FR-C12).
import { t } from '#lib/i18n/index.ts';
import type { Message, PeerView } from '#lib/ipc/backend.ts';
import { shownName, supports, unsupportedReason } from '#lib/features/peers/peers.ts';

export type Change = 'edit' | 'delete';

/** Your own, not deleted text message. */
export const isOwnText = (m: Message): boolean =>
	m.direction === 'outgoing' && m.kind === 'text' && m.deleted_at === null;

/**
 * `null`: not offered at all (not yours). Otherwise whether it can be
 * done now and, if not, the reason to show.
 */
export function changeState(
	m: Message,
	peer: PeerView,
	change: Change
): { ok: true } | { ok: false; reason: string } | null {
	if (!isOwnText(m)) return null;
	// Never left this device: changes stay local.
	if (m.status === 'queued') return { ok: true };
	if (supports(peer, change)) {
		return peer.connected
			? { ok: true }
			: { ok: false, reason: t('chat.needs_online', { name: shownName(peer) }) };
	}
	return { ok: false, reason: unsupportedReason(peer, change) ?? '' };
}
