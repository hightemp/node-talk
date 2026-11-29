// Peer card (T-815): detail rows and the peer's shared files.
import { t, type MessageKey } from '#lib/i18n/index.ts';
import { formatDate } from '#lib/i18n/format.ts';
import type { PeerView, Transfer } from '#lib/ipc/backend.ts';
import { iconFor } from '#lib/features/transfers/progress.ts';
import { capLabels, isEncrypted, peerAddress, relativeTime } from './peers.ts';

export type PanelTab = 'info' | 'files';

export interface DetailRow {
	label: MessageKey;
	value: string;
}

const PLATFORMS: Record<string, string> = {
	linux: 'Linux',
	windows: 'Windows',
	macos: 'macOS',
	android: 'Android',
	ios: 'iOS'
};

const date = (sec: number, locale: string) => formatDate(sec, locale, { dateStyle: 'medium' });

/** What we know about a peer, skipping unknown fields. */
export function peerDetails(p: PeerView, nowSec: number, locale: string): DetailRow[] {
	const rows: DetailRow[] = [];
	const address = peerAddress(p);
	if (address) rows.push({ label: 'panel.address', value: address });
	rows.push({
		label: 'panel.protocol',
		value: p.outdated
			? t('peers.outdated')
			: isEncrypted(p)
				? t('peers.proto_v2')
				: t('peers.proto_v1')
	});
	const features = capLabels(p.shared_caps);
	if (features.length) rows.push({ label: 'panel.features', value: features.join(', ') });
	if (p.app_version) rows.push({ label: 'panel.version', value: p.app_version });
	if (p.platform)
		rows.push({ label: 'panel.platform', value: PLATFORMS[p.platform] ?? p.platform });
	if (!p.online && p.last_seen)
		rows.push({ label: 'panel.last_seen', value: relativeTime(p.last_seen, nowSec, locale) });
	rows.push({ label: 'panel.first_seen', value: date(p.created_at, locale) });
	return rows;
}

export interface SharedFiles {
	images: Transfer[];
	files: Transfer[];
}

/** Files exchanged with the peer, newest first; failed/cancelled left out. */
export function sharedFiles(transfers: Iterable<Transfer>, peerId: string): SharedFiles {
	const mine = [...transfers]
		.filter((x) => x.peer_id === peerId && x.state !== 'failed' && x.state !== 'cancelled')
		.sort((a, b) => (b.started_at ?? 0) - (a.started_at ?? 0));
	return {
		images: mine.filter((x) => iconFor(x.file_name, x.mime ?? null) === 'image'),
		files: mine.filter((x) => iconFor(x.file_name, x.mime ?? null) !== 'image')
	};
}
