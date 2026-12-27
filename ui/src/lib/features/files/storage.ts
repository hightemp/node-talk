// Access to shared storage by path (T-1507). Android serves shares and
// lists "This device" with plain file paths, which needs "all files
// access" (11+) or the storage permissions (8-10); desktops need nothing.
import { call, commands } from '#lib/ipc/index.ts';
import { isTauri } from '#lib/stores/app.ts';
import { detectPlatform } from '#lib/ui/util.ts';

export interface StorageAccess {
	granted(): Promise<boolean>;
	/** Opens the system screen that grants it; check again on return. */
	request(): Promise<void>;
}

export const tauriStorage: StorageAccess = {
	granted: () => commands.storageAccess(),
	request: async () => {
		await call(commands.requestStorageAccess());
	}
};

export interface MockStorage extends StorageAccess {
	requests: number;
	grant(): void;
}

export function createMockStorage(granted = false): MockStorage {
	let on = granted;
	const s: MockStorage = {
		requests: 0,
		granted: () => Promise.resolve(on),
		request: () => {
			s.requests++;
			return Promise.resolve();
		},
		grant: () => {
			on = true;
		}
	};
	return s;
}

/** Android inside Tauri only; elsewhere files are reachable as they are. */
export function appStorage(): StorageAccess | undefined {
	return isTauri() && detectPlatform() === 'android' ? tauriStorage : undefined;
}

/**
 * Tracks whether access is granted: checks now and whenever the window
 * gets focus back (the user returns from system settings). Returns a
 * cleanup function.
 */
export function watchStorage(s: StorageAccess, onchange: (granted: boolean) => void): () => void {
	const check = () => void s.granted().then(onchange, () => onchange(false));
	check();
	const onVisible = () => {
		if (document.visibilityState === 'visible') check();
	};
	window.addEventListener('focus', check);
	document.addEventListener('visibilitychange', onVisible);
	return () => {
		window.removeEventListener('focus', check);
		document.removeEventListener('visibilitychange', onVisible);
	};
}
