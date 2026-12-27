// This device's shared folders (T-1505, PRD §5.4.1): the core inside
// Tauri, an in-memory list in tests and the browser demo.
import { call, commands } from '#lib/ipc/index.ts';
import type { ShareConfig } from '#lib/ipc/bindings.ts';
import { isTauri } from '#lib/stores/app.ts';
import { detectPlatform } from '#lib/ui/util.ts';

export type { ShareConfig };

export interface SharesApi {
	list(): Promise<ShareConfig[]>;
	/** Creates (empty `id`) or replaces a share; the core validates it. */
	save(share: ShareConfig): Promise<ShareConfig>;
	remove(id: string): Promise<void>;
	/** Android: the system folder picker, as a path on the device; null
	 * when cancelled (T-1507). Desktops use the dialog plugin. */
	pickFolder?: () => Promise<string | null>;
}

export const tauriSharesApi: SharesApi = {
	list: () => call(commands.shares()),
	save: (share) => call(commands.saveShare(share)),
	remove: async (id) => {
		await call(commands.deleteShare(id));
	}
};

export interface MockSharesApi extends SharesApi {
	saved: ShareConfig[];
	removed: string[];
}

/** `reject`: every save fails with this message (validation tests). */
export function createMockSharesApi(
	seed: ShareConfig[] = [],
	opts: { reject?: string } = {}
): MockSharesApi {
	let shares = seed.map((s) => ({ ...s }));
	let next = 1;
	const api: MockSharesApi = {
		saved: [],
		removed: [],
		list: () => Promise.resolve(shares.map((s) => ({ ...s }))),
		save: (share) => {
			api.saved.push(structuredClone(share));
			if (opts.reject) return Promise.reject(new Error(opts.reject));
			const stored = {
				...share,
				id: share.id || `share-${next++}`,
				created_at: share.created_at || 1_736_900_000
			};
			shares = shares.some((s) => s.id === stored.id)
				? shares.map((s) => (s.id === stored.id ? stored : s))
				: [...shares, stored];
			return Promise.resolve({ ...stored });
		},
		remove: (id) => {
			api.removed.push(id);
			shares = shares.filter((s) => s.id !== id);
			return Promise.resolve();
		}
	};
	return api;
}

let demo: MockSharesApi | undefined;

/** The core inside Tauri, an in-memory list in the browser demo. */
export function appSharesApi(): SharesApi {
	if (!isTauri()) return (demo ??= createMockSharesApi());
	return detectPlatform() === 'android'
		? { ...tauriSharesApi, pickFolder: () => call(commands.pickShareFolder()) }
		: tauriSharesApi;
}
