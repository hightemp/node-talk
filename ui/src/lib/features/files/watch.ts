// Waits for transfers started from the Files section (T-1506), so a move
// deletes its source only after everything arrived.
import type { Transfer } from '#lib/ipc/bindings.ts';

const ENDED = new Set(['done', 'failed', 'cancelled']);

/**
 * `get` reads the live transfer (the transfers store); the result
 * resolves when all `ids` ended, `true` if every one is done.
 */
export function watchTransfers(
	get: (id: string) => Transfer | undefined,
	everyMs = 500
): (ids: string[]) => Promise<boolean> {
	return (ids) =>
		new Promise((resolve) => {
			const check = () => {
				const ts = ids.map(get);
				if (ts.every((t) => t && ENDED.has(t.state))) {
					resolve(ts.every((t) => t?.state === 'done'));
					return;
				}
				setTimeout(check, everyMs);
			};
			check();
		});
}

/**
 * Waits for a copy between folders of this device (T-1510): `get` reads
 * the job's state (the transfers store); resolves `true` once it is done,
 * `false` if it failed or was cancelled.
 */
export function watchLocalJob(
	get: (id: string) => 'running' | 'done' | 'failed' | 'cancelled' | undefined,
	everyMs = 300
): (id: string) => Promise<boolean> {
	return (id) =>
		new Promise((resolve) => {
			const check = () => {
				const state = get(id);
				if (state && state !== 'running') {
					resolve(state === 'done');
					return;
				}
				setTimeout(check, everyMs);
			};
			check();
		});
}
