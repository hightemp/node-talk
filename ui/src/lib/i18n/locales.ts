// Locale registry (FR-L3): adding a language = a catalog in ui/messages/
// plus one entry here. English is the default and the fallback.
import en from '../../../messages/en.json';
import ru from '../../../messages/ru.json';

export type Messages = Record<string, string | Record<string, string>>;

export interface LocaleInfo {
	code: string;
	/** Name in the language itself, as shown in the language picker. */
	nativeName: string;
	dir: 'ltr' | 'rtl';
	messages: Messages;
}

export const LOCALES: LocaleInfo[] = [
	{ code: 'en', nativeName: 'English', dir: 'ltr', messages: en },
	{ code: 'ru', nativeName: 'Русский', dir: 'ltr', messages: ru }
];

export const DEFAULT_LOCALE = 'en';

/** Typed message keys, derived from the English catalog. */
export type MessageKey = keyof typeof en;
