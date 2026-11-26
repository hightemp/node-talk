// Reactions (T-907): chips under a message and who may add them.
import { t } from '#lib/i18n/index.ts';
import type { Message, PeerView } from '#lib/ipc/backend.ts';
import { shownName, supports, unsupportedReason } from '#lib/features/peers/peers.ts';

/** Reactions offered first in the picker. */
export const QUICK_REACTIONS = ['👍', '❤️', '😂', '😮', '😢', '🎉'];

export interface ReactionChip {
	emoji: string;
	count: number;
	/** You reacted with it. */
	mine: boolean;
	/** `self` or peer ids, in the order they reacted. */
	authors: string[];
}

/** One chip per emoji, in the order emoji first appeared. */
export function chips(reactions: Message['reactions']): ReactionChip[] {
	const out: ReactionChip[] = [];
	for (const r of reactions) {
		let chip = out.find((c) => c.emoji === r.emoji);
		if (!chip) {
			chip = { emoji: r.emoji, count: 0, mine: false, authors: [] };
			out.push(chip);
		}
		chip.count += 1;
		chip.authors.push(r.author);
		if (r.author === 'self') chip.mine = true;
	}
	return out;
}

/** Whether you can react now; the reason otherwise (FR-C12). */
export function reactState(
	m: Message,
	peer: PeerView
): { ok: true } | { ok: false; reason: string } | null {
	if (m.deleted_at !== null) return null;
	if (supports(peer, 'react')) {
		return peer.connected
			? { ok: true }
			: { ok: false, reason: t('chat.needs_online', { name: shownName(peer) }) };
	}
	return { ok: false, reason: unsupportedReason(peer, 'react') ?? '' };
}
