// Image viewer (T-909): which transfers are pictures, paging and zoom.
import type { Transfer } from '#lib/ipc/backend.ts';
import { iconFor } from './progress.ts';

export const ZOOM = { min: 0.25, max: 8, step: 1.25 } as const;

export const isPicture = (t: Transfer): boolean =>
	t.has_thumb || iconFor(t.file_name, t.mime ?? null) === 'image';

/** The full picture can be shown (own file, or received completely). */
export const fullAvailable = (t: Transfer): boolean =>
	t.direction === 'outgoing' ? t.state !== 'cancelled' : t.state === 'done';

/** Pictures of a chat in chat order (failed and cancelled left out). */
export function pictures(transfers: Transfer[], peerId: string): Transfer[] {
	return transfers
		.filter(
			(t) =>
				t.peer_id === peerId &&
				isPicture(t) &&
				t.state !== 'failed' &&
				t.state !== 'cancelled'
		)
		.sort((a, b) => (a.started_at ?? 0) - (b.started_at ?? 0));
}

/** Next zoom level in `dir` (1 in, -1 out), clamped. */
export function zoomed(current: number, dir: 1 | -1): number {
	const next = dir > 0 ? current * ZOOM.step : current / ZOOM.step;
	return Math.min(ZOOM.max, Math.max(ZOOM.min, Math.round(next * 100) / 100));
}

/** Index after paging, clamped to the list (no wrap-around). */
export function paged(index: number, count: number, dir: 1 | -1): number {
	return Math.min(count - 1, Math.max(0, index + dir));
}
