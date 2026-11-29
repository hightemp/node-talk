// App-wide i18n instance. Components call `t('key')`; reading the
// reactive locale inside makes every string update on a language switch.
import { call, commands } from '#lib/ipc/index.ts';
import { appSettingsApi } from '#lib/features/settings/api.ts';
import { I18n, resolveLocale, type Params } from './i18n.svelte.ts';
import { DEFAULT_LOCALE, LOCALES, type MessageKey } from './locales.ts';

export { I18n, resolveLocale } from './i18n.svelte.ts';
export { LOCALES, type MessageKey, type LocaleInfo } from './locales.ts';

/** Setting key shared with the core and 0.1.x (`en`, `ru`, `system`). */
export const LANGUAGE_KEY = 'i18n.language';

export const i18n = new I18n(
	LOCALES,
	DEFAULT_LOCALE,
	typeof document === 'undefined' ? null : document.documentElement
);

export const t = (key: MessageKey, params?: Params): string => i18n.t(key, params);

const supported = LOCALES.map((l) => l.code);

/** Applies the saved language preference (defaults to English). */
export async function initI18n(): Promise<void> {
	let preference: string | null = null;
	try {
		preference = await appSettingsApi().get(LANGUAGE_KEY);
	} catch {
		// No settings: keep the default.
	}
	i18n.setLocale(resolveLocale(preference, navigator.language, supported));
}

/** Changes and persists the language (`system` follows the OS). */
export async function setLanguage(preference: string): Promise<void> {
	i18n.setLocale(resolveLocale(preference, navigator.language, supported));
	await call(commands.setLanguage(preference));
}
