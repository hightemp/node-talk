import { commands } from '#lib/ipc/index.ts';

/**
 * Shows the native window once the UI has painted (the window starts
 * hidden to avoid a blank flash). Safe to call outside Tauri.
 */
export async function signalReady(): Promise<void> {
	try {
		await commands.windowReady();
	} catch {
		// Not running inside Tauri (browser dev server, tests).
	}
}
