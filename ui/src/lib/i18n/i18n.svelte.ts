// Runtime i18n (T-708): typed keys, {placeholders}, CLDR plurals via
// Intl.PluralRules, English fallback, live locale switching ($state).
import { DEFAULT_LOCALE, type LocaleInfo, type MessageKey } from './locales.ts';

export type Params = Record<string, string | number>;

/** Picks the UI locale from the stored preference (`en`, `ru`, `system`). */
export function resolveLocale(
	preference: string | null,
	systemLocale: string,
	supported: string[]
): string {
	if (preference && preference !== 'system') {
		return supported.includes(preference) ? preference : DEFAULT_LOCALE;
	}
	if (preference === 'system') {
		const base = systemLocale.toLowerCase().split(/[-_]/)[0];
		if (supported.includes(base)) return base;
	}
	return DEFAULT_LOCALE;
}

function interpolate(template: string, params: Params): string {
	return template.replace(/\{(\w+)\}/g, (all, name: string) =>
		name in params ? String(params[name]) : all
	);
}

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

export class I18n<K extends string = MessageKey> {
	locale = $state(DEFAULT_LOCALE);
	#locales: LocaleInfo[];
	#root: HTMLElement | null;

	constructor(locales: LocaleInfo[], initial: string, root: HTMLElement | null = null) {
		this.#locales = locales;
		this.#root = root;
		this.setLocale(initial);
	}

	get locales(): readonly LocaleInfo[] {
		return this.#locales;
	}

	#info(code: string): LocaleInfo | undefined {
		return this.#locales.find((l) => l.code === code);
	}

	setLocale(code: string): void {
		const info = this.#info(code) ?? this.#info(DEFAULT_LOCALE)!;
		this.locale = info.code;
		if (this.#root) {
			this.#root.lang = info.code;
			this.#root.dir = info.dir;
		}
	}

	/** Translates `key`; plural messages pick a form by `params.count`. */
	t(key: K, params: Params = {}): string {
		const lookup = (code: string) => this.#info(code)?.messages[key];
		let entry = lookup(this.locale);
		let locale = this.locale;
		if (entry === undefined) {
			entry = lookup(DEFAULT_LOCALE);
			locale = DEFAULT_LOCALE;
		}
		if (entry === undefined) return key;
		if (typeof entry === 'string') return interpolate(entry, params);
		const count = Number(params.count ?? 0);
		const form = new Intl.PluralRules(locale).select(count);
		return interpolate(entry[form] ?? entry.other ?? '', {
			...params,
			count: this.number(count)
		});
	}

	number(n: number): string {
		return new Intl.NumberFormat(this.locale).format(n);
	}

	/** Human-readable size with binary multiples (1 KB = 1024 B). */
	fileSize(bytes: number): string {
		let value = bytes;
		let unit = 0;
		while (value >= 1024 && unit < UNITS.length - 1) {
			value /= 1024;
			unit++;
		}
		const digits = unit === 0 || value >= 10 ? 0 : 1;
		const num = new Intl.NumberFormat(this.locale, { maximumFractionDigits: digits }).format(
			value
		);
		return `${num} ${UNITS[unit]}`;
	}

	/** Time of day for a unix timestamp in seconds. */
	time(ts: number): string {
		return new Intl.DateTimeFormat(this.locale, { hour: '2-digit', minute: '2-digit' }).format(
			ts * 1000
		);
	}

	/** Calendar date for a unix timestamp in seconds. */
	date(ts: number): string {
		return new Intl.DateTimeFormat(this.locale, { dateStyle: 'long' }).format(ts * 1000);
	}
}
