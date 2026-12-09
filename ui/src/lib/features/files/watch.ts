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
