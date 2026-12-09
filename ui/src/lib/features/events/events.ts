// Event log screen helpers (T-808): kind labels, text search, file names.
import { t, type MessageKey } from '#lib/i18n/index.ts';
import type { ExportFormat } from '#lib/ipc/bindings.ts';
import type { LogEvent } from '#lib/ipc/backend.ts';

/** Kinds the core logs (nodetalk-core events.rs), in display order. */
const KIND_LABELS = {
	peer_discovered: 'events.kind_peer_discovered',
	peer_lost: 'events.kind_peer_lost',
	trust_accepted: 'events.kind_trust_accepted',
	key_changed: 'events.kind_key_changed',
	proto_upgraded: 'events.kind_proto_upgraded',
	downgrade_rejected: 'events.kind_downgrade_rejected',
	file_offered: 'events.kind_file_offered',
	file_accepted: 'events.kind_file_accepted',
	file_rejected: 'events.kind_file_rejected',
	file_paused: 'events.kind_file_paused',
	file_resumed: 'events.kind_file_resumed',
	file_failed: 'events.kind_file_failed',
	file_completed: 'events.kind_file_completed',
	queue_flushed: 'events.kind_queue_flushed',
	import_done: 'events.kind_import_done',
	identity_conflict: 'events.kind_identity_conflict',
	share_browse: 'events.kind_share_browse',
	share_mkdir: 'events.kind_share_mkdir',
	share_rename: 'events.kind_share_rename',
	share_delete: 'events.kind_share_delete',
	share_denied: 'events.kind_share_denied',
	share_download: 'events.kind_share_download',
	share_upload: 'events.kind_share_upload'
} as const satisfies Record<string, MessageKey>;

export type EventKind = keyof typeof KIND_LABELS;
export const EVENT_KINDS = Object.keys(KIND_LABELS) as EventKind[];

export function kindLabel(kind: string): string {
	return kind in KIND_LABELS ? t(KIND_LABELS[kind as EventKind]) : kind;
}

export function matchesQuery(
	e: LogEvent,
	query: string,
	peerName: (id: string) => string | undefined
): boolean {
	const q = query.trim().toLocaleLowerCase();
	if (!q) return true;
	return [e.text ?? '', kindLabel(e.kind), e.kind, e.peer_id ? (peerName(e.peer_id) ?? '') : '']
		.join('\n')
		.toLocaleLowerCase()
		.includes(q);
}

export function exportFileName(format: ExportFormat, at = new Date()): string {
	const p = (n: number) => String(n).padStart(2, '0');
	const day = `${at.getFullYear()}-${p(at.getMonth() + 1)}-${p(at.getDate())}`;
	return `nodetalk-events-${day}.${format}`;
}
