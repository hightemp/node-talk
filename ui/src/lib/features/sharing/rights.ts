// Rights a share gives a peer (PRD FR-SH2), in the core's order.
import type { MessageKey } from '#lib/i18n/index.ts';

export const RIGHTS = ['list', 'download', 'upload', 'overwrite', 'rename', 'delete'] as const;
export type Right = (typeof RIGHTS)[number];

export const RIGHT_LABELS = {
	list: 'sharing.right_list',
	download: 'sharing.right_download',
	upload: 'sharing.right_upload',
	overwrite: 'sharing.right_overwrite',
	rename: 'sharing.right_rename',
	delete: 'sharing.right_delete'
} as const satisfies Record<Right, MessageKey>;

/** What a newly allowed peer starts with: look and download. */
export const DEFAULT_RIGHTS: Right[] = ['list', 'download'];

/** Rights in the core's order, without duplicates. */
export function ordered(rights: Iterable<string>): Right[] {
	const set = new Set(rights);
	return RIGHTS.filter((r) => set.has(r));
}

/** The last segment of a folder path (default share name). */
export function folderName(path: string): string {
	const parts = path.split(/[\\/]/).filter(Boolean);
	return parts.at(-1) ?? path;
}
