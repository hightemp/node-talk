// Theme bootstrap: load saved settings from the core, then keep the
// document in sync. Outside Tauri the demo settings are used.
import { call, commands } from '#lib/ipc/index.ts';
import { appSettingsApi } from '#lib/features/settings/api.ts';
import { ThemeController, THEME_KEYS, settingsFromStored } from './controller.svelte.ts';

export { ThemeController, THEME_KEYS } from './controller.svelte.ts';
export * from './theme.ts';

let instance: ThemeController | null = null;

async function readSetting(key: string): Promise<string | null> {
	try {
		return await appSettingsApi().get(key);
	} catch {
		return null;
	}
}

/** Loads the theme and applies it to the document (idempotent). */
export async function initTheme(
	root: HTMLElement = document.documentElement
): Promise<ThemeController> {
	if (instance) return instance;
	const keys = Object.values(THEME_KEYS);
	const values = await Promise.all(keys.map(readSetting));
	const stored = new Map<string, string | null>(keys.map((k, i) => [k, values[i]]));
	instance = new ThemeController(
		settingsFromStored((k) => stored.get(k) ?? null),
		{
			persist: (key, value) => call(commands.setSetting(key, value)),
			windowBg: (hex) => call(commands.setWindowBackground(hex)),
			media: window.matchMedia('(prefers-color-scheme: dark)')
		}
	);
	instance.attach(root);
	return instance;
}

/** The active theme, or null before {@link initTheme} (tests, early boot). */
export function currentTheme(): ThemeController | null {
	return instance;
}

/** The active theme (after {@link initTheme}). */
export function useTheme(): ThemeController {
	if (!instance) throw new Error('initTheme() has not run');
	return instance;
}
