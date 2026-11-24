// Transfers screen (T-807): filters, bulk actions and the header summary.
import type { Transfer } from '#lib/ipc/backend.ts';

export const STATE_FILTERS = ['all', 'active', 'done', 'failed'] as const;
export type StateFilter = (typeof STATE_FILTERS)[number];
export const DIR_FILTERS = ['all', 'incoming', 'outgoing'] as const;
export type DirFilter = (typeof DIR_FILTERS)[number];

export interface TransferFilter {
	state: StateFilter;
	dir: DirFilter;
	query: string;
}

export const isRunning = (t: Transfer): boolean =>
	t.state === 'pending' || t.state === 'active' || t.state === 'paused';

export const isFinished = (t: Transfer): boolean => !isRunning(t);

function matchesState(t: Transfer, state: StateFilter): boolean {
	switch (state) {
		case 'all':
			return true;
		case 'active':
			return isRunning(t);
		case 'done':
			return t.state === 'done';
		case 'failed':
			return t.state === 'failed' || t.state === 'cancelled';
	}
}

export function filterTransfers(
	list: Transfer[],
	filter: TransferFilter,
	peerName: (peerId: string) => string | undefined
): Transfer[] {
	const q = filter.query.trim().toLocaleLowerCase();
	return list.filter(
		(t) =>
			matchesState(t, filter.state) &&
			(filter.dir === 'all' || t.direction === filter.dir) &&
			(!q ||
				t.file_name.toLocaleLowerCase().includes(q) ||
				(peerName(t.peer_id) ?? '').toLocaleLowerCase().includes(q))
	);
}

export const BULK_ACTIONS = ['pause', 'resume', 'cancel', 'clear'] as const;
export type BulkAction = (typeof BULK_ACTIONS)[number];

const FITS: Record<BulkAction, (t: Transfer) => boolean> = {
	pause: (t) => t.state === 'active',
	resume: (t) => t.state === 'paused',
	cancel: isRunning,
	clear: isFinished
};

export const bulkTargets = (selected: Transfer[], action: BulkAction): Transfer[] =>
	selected.filter(FITS[action]);

export const bulkActions = (selected: Transfer[]): BulkAction[] =>
	BULK_ACTIONS.filter((a) => selected.some(FITS[a]));

export interface Summary {
	running: number;
	finished: number;
	/** Bytes done and total over running transfers. */
	done: number;
	total: number;
}

export function summarize(list: Transfer[]): Summary {
	const s: Summary = { running: 0, finished: 0, done: 0, total: 0 };
	for (const t of list) {
		if (isRunning(t)) {
			s.running++;
			s.done += t.bytes_done;
			s.total += t.file_size;
		} else s.finished++;
	}
	return s;
}
