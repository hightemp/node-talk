import { describe, expect, it } from 'vitest';
import { I18n, resolveLocale } from './i18n.svelte.ts';
import type { LocaleInfo } from './locales.ts';

const en = {
	greet: 'Hello, {name}!',
	plain: 'Plain',
	items: { one: '{count} item', other: '{count} items' }
};
const ru = {
	greet: 'Привет, {name}!',
	items: {
		one: '{count} элемент',
		few: '{count} элемента',
		many: '{count} элементов',
		other: '{count} элемента'
	}
};
const locales: LocaleInfo[] = [
	{ code: 'en', nativeName: 'English', dir: 'ltr', messages: en },
	{ code: 'ru', nativeName: 'Русский', dir: 'ltr', messages: ru },
	{ code: 'xx', nativeName: 'Fixture', dir: 'rtl', messages: { plain: 'Ϸlain' } }
];

describe('i18n', () => {
	it('translates with interpolation and English fallback', () => {
		const i18n = new I18n<string>(locales, 'ru');
		expect(i18n.t('greet', { name: 'Аня' })).toBe('Привет, Аня!');
		expect(i18n.t('plain')).toBe('Plain');
		expect(i18n.t('missing.key')).toBe('missing.key');
	});

	it('uses CLDR plural rules per locale', () => {
		const i18n = new I18n<string>(locales, 'en');
		expect(i18n.t('items', { count: 1 })).toBe('1 item');
		expect(i18n.t('items', { count: 5 })).toBe('5 items');
		i18n.setLocale('ru');
		expect([1, 3, 5, 21, 22, 25].map((n) => i18n.t('items', { count: n }))).toEqual([
			'1 элемент',
			'3 элемента',
			'5 элементов',
			'21 элемент',
			'22 элемента',
			'25 элементов'
		]);
	});

	it('switches at runtime and updates <html lang dir>', () => {
		const html = document.createElement('html');
		const i18n = new I18n<string>(locales, 'en', html);
		expect(html.lang).toBe('en');
		i18n.setLocale('xx');
		expect(i18n.locale).toBe('xx');
		expect(i18n.t('plain')).toBe('Ϸlain');
		expect(html.dir).toBe('rtl');
		i18n.setLocale('unknown');
		expect(i18n.locale).toBe('en');
	});

	it('resolves the "system" preference against supported locales', () => {
		const codes = locales.map((l) => l.code);
		expect(resolveLocale('ru', 'en-US', codes)).toBe('ru');
		expect(resolveLocale('system', 'ru-RU', codes)).toBe('ru');
		expect(resolveLocale('system', 'de-DE', codes)).toBe('en');
		expect(resolveLocale(null, 'ru-RU', codes)).toBe('en');
		expect(resolveLocale('fr', 'ru-RU', codes)).toBe('en');
	});

	it('formats numbers, sizes and dates for the locale', () => {
		const i18n = new I18n<string>(locales, 'ru');
		expect(i18n.number(1234567)).toBe(new Intl.NumberFormat('ru').format(1234567));
		expect(i18n.fileSize(0)).toMatch(/^0/);
		expect(i18n.fileSize(1536)).toMatch(/1,5/);
		i18n.setLocale('en');
		expect(i18n.fileSize(3 * 1024 * 1024)).toMatch(/^3(\.0)? MB$/);
		expect(i18n.time(0)).toBeTruthy();
	});
});
