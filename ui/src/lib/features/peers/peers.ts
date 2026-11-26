// Peer list logic (T-801): filtering, the presence tooltip and the
// context menu. Pure, so the component stays thin.
import { t, type MessageKey } from '#lib/i18n/index.ts';
import type { PeerView, Trust } from '#lib/ipc/backend.ts';
import type { MenuEntry } from '#lib/ui/index.ts';

export type PeerFilter = 'all' | 'online' | 'unread' | 'blocked';

export const PEER_FILTERS: PeerFilter[] = ['all', 'online', 'unread', 'blocked'];

export const shownName = (p: PeerView): string => p.display_name || p.nickname;

export function filterPeers(
	peers: PeerView[],
	query: string,
	filter: PeerFilter,
	unread: (id: string) => number
): PeerView[] {
	const q = query.trim().toLocaleLowerCase();
	return peers.filter((p) => {
		if (filter === 'blocked' ? p.trust !== 'blocked' : p.trust === 'blocked') return false;
		if (filter === 'online' && !p.online) return false;
		if (filter === 'unread' && unread(p.id) === 0) return false;
		if (!q) return true;
		return [p.display_name, p.nickname, p.last_ip].some((s) =>
			s?.toLocaleLowerCase().includes(q)
		);
	});
}

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
	['day', 86400],
	['hour', 3600],
	['minute', 60]
];

/** "5 minutes ago", "yesterday", "now" in `locale`. */
export function relativeTime(thenSec: number, nowSec: number, locale: string): string {
	const fmt = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
	const diff = thenSec - nowSec;
	for (const [unit, size] of UNITS) {
		if (Math.abs(diff) >= size) return fmt.format(Math.trunc(diff / size), unit);
	}
	return fmt.format(0, 'second');
}

/** Lines of the online-dot tooltip (FR-U8). */
export function presenceLines(p: PeerView, nowSec: number, locale: string): string[] {
	const lines = [
		p.online
			? t('peers.online')
			: p.last_seen
				? t('peers.last_seen', { when: relativeTime(p.last_seen, nowSec, locale) })
				: t('peers.never_seen')
	];
	if (p.last_ip) lines.push(p.last_port ? `${p.last_ip}:${p.last_port}` : p.last_ip);
	if (p.app_version) lines.push(t('peers.version', { version: p.app_version }));
	if (p.platform) lines.push(p.platform);
	lines.push(isEncrypted(p) ? t('peers.proto_v2') : t('peers.proto_v1'));
	return lines;
}

export interface PeerActions {
	rename(p: PeerView): void;
	setPinned(p: PeerView, pinned: boolean): void;
	setMuted(p: PeerView, muted: boolean): void;
	copySafetyCode(p: PeerView): void;
	setTrust(p: PeerView, trust: Trust): void;
	remove(p: PeerView): void;
}

export function peerMenu(p: PeerView, a: PeerActions): MenuEntry[] {
	const blocked = p.trust === 'blocked';
	const entries: MenuEntry[] = [
		{ id: 'rename', label: t('peers.rename'), icon: 'edit', onSelect: () => a.rename(p) },
		{
			id: 'pin',
			label: t(p.pinned ? 'peers.unpin' : 'peers.pin'),
			icon: 'pin',
			onSelect: () => a.setPinned(p, !p.pinned)
		},
		{
			id: 'mute',
			label: t(p.muted ? 'peers.unmute' : 'peers.mute'),
			icon: 'mute',
			onSelect: () => a.setMuted(p, !p.muted)
		},
		{
			id: 'copy-safety',
			label: t('peers.copy_safety_code'),
			icon: 'copy',
			disabled: !p.pubkey,
			onSelect: () => a.copySafetyCode(p)
		},
		{ separator: true }
	];
	if (p.trust === 'unknown')
		entries.push({
			id: 'trust',
			label: t('peers.trust'),
			icon: 'trusted',
			onSelect: () => a.setTrust(p, 'trusted')
		});
	if (p.trust === 'trusted')
		entries.push({
			id: 'untrust',
			label: t('peers.revoke_trust'),
			icon: 'unencrypted',
			onSelect: () => a.setTrust(p, 'unknown')
		});
	entries.push(
		blocked
			? {
					id: 'unblock',
					label: t('peers.unblock'),
					icon: 'block',
					onSelect: () => a.setTrust(p, 'unknown')
				}
			: {
					id: 'block',
					label: t('peers.block'),
					icon: 'block',
					danger: true,
					onSelect: () => a.setTrust(p, 'blocked')
				},
		{
			id: 'remove',
			label: t('peers.remove'),
			icon: 'delete',
			danger: true,
			onSelect: () => a.remove(p)
		}
	);
	return entries;
}

/** Last known `ip:port` (`[v6]:port`), or `ip` alone without a port. */
export function peerAddress(p: Pick<PeerView, 'last_ip' | 'last_port'>): string | null {
	if (!p.last_ip) return null;
	const host = p.last_ip.includes(':') ? `[${p.last_ip}]` : p.last_ip;
	return p.last_port ? `${host}:${p.last_port}` : p.last_ip;
}

/** Splits a safety code into rows of three groups for easier comparison. */
export function safetyRows(code: string, perRow = 3): string[] {
	const groups = code.split(/\s+/).filter(Boolean);
	const rows: string[] = [];
	for (let i = 0; i < groups.length; i += perRow)
		rows.push(groups.slice(i, i + perRow).join(' '));
	return rows;
}

/**
 * Whether chatting with the peer is encrypted: the live session when
 * connected (a peer allowed to downgrade talks plain v1), else whether a
 * key is bound (the next session will be v2).
 */
export function isEncrypted(
	p: Pick<PeerView, 'connected' | 'encrypted' | 'pubkey' | 'proto_max'>
): boolean {
	return p.connected ? p.encrypted : p.proto_max >= 2 && !!p.pubkey;
}

/** Capability names (docs/PROTOCOL.md §11). */
export type Cap =
	| 'noise'
	| 'reply'
	| 'edit'
	| 'delete'
	| 'react'
	| 'md'
	| 'thumb'
	| 'caption'
	| 'queue'
	| 'read_upto'
	| 'profile';

/** A feature can be used with the peer now (both sides have it, v2). */
export const supports = (p: Pick<PeerView, 'shared_caps'>, cap: Cap): boolean =>
	p.shared_caps.includes(cap);

/**
 * Why a feature is unavailable (FR-C12), for the tooltip of a disabled
 * control; `null` when it can be used.
 */
export function unsupportedReason(
	p: Pick<PeerView, 'shared_caps' | 'caps' | 'connected' | 'encrypted' | 'pubkey' | 'proto_max'>,
	cap: Cap
): string | null {
	if (supports(p, cap)) return null;
	if (!isEncrypted(p)) return t('caps.needs_v2');
	if (!p.caps.includes(cap)) return t('caps.peer_lacks');
	return t('caps.not_here');
}

const CAP_LABELS: Record<Cap, MessageKey> = {
	noise: 'caps.noise',
	reply: 'caps.reply',
	edit: 'caps.edit',
	delete: 'caps.delete',
	react: 'caps.react',
	md: 'caps.md',
	thumb: 'caps.thumb',
	caption: 'caps.caption',
	queue: 'caps.queue',
	read_upto: 'caps.read_upto',
	profile: 'caps.profile'
};

/** Human names of known capabilities, unknown ones skipped. */
export function capLabels(caps: string[]): string[] {
	return caps.filter((c): c is Cap => c in CAP_LABELS).map((c) => t(CAP_LABELS[c]));
}
