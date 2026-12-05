import { describe, expect, it, vi } from 'vitest';
import {
	RECENT_MAX,
	createEmojiLoader,
	parseEmojiSet,
	parseRecent,
	parseTone,
	pushRecent,
	searchEmoji,
	searchLocales,
	withTone
} from './emoji.ts';

const TONES = ['👍🏻', '👍🏼', '👍🏽', '👍🏾', '👍🏿'];
const raw = {
	groups: [
		{ id: 'smileys' as const, items: [['😀'], ['😺']] as [string][] },
		{ id: 'people' as const, items: [['👍', TONES]] as [string, string[]][] }
	]
};
const names = ['grinning face|face grin happy', 'grinning cat|cat face', 'thumbs up|+1 yes like'];

describe('emoji set', () => {
	it('pairs names with emoji in order and finds any form', () => {
		const set = parseEmojiSet(raw, names);
		expect(set.groups.map((g) => g.items.map((e) => e.label))).toEqual([
			['grinning face', 'grinning cat'],
			['thumbs up']
		]);
		expect(set.byChar.get('👍🏽')?.char).toBe('👍');
	});

	it('searches every word in names and keywords, name prefixes first', () => {
		const set = parseEmojiSet(raw, names);
		expect(searchEmoji(set, 'cat').map((e) => e.char)).toEqual(['😺']);
		expect(searchEmoji(set, 'GRIN').map((e) => e.char)).toEqual(['😀', '😺']);
		expect(searchEmoji(set, 'face cat').map((e) => e.char)).toEqual(['😺']);
		expect(searchEmoji(set, 'like').map((e) => e.char)).toEqual(['👍']);
		expect(searchEmoji(set, '  ')).toEqual([]);
		expect(searchEmoji(set, 'grin', 1)).toHaveLength(1);
	});

	it('treats ё as е in Russian search', () => {
		const set = parseEmojiSet({ groups: [{ id: 'animals', items: [['🦔']] }] }, ['ёж|ежик']);
		expect(searchEmoji(set, 'еж').map((e) => e.char)).toEqual(['🦔']);
		expect(searchEmoji(set, 'Ёжик').map((e) => e.char)).toEqual(['🦔']);
	});

	it('finds by names in other languages but labels in the first', () => {
		const set = parseEmojiSet(raw, names, [['улыбка|радость', 'кот|котик', 'класс|да']]);
		expect(searchEmoji(set, 'кот').map((e) => [e.char, e.label])).toEqual([
			['😺', 'grinning cat']
		]);
		expect(searchEmoji(set, 'cat').map((e) => e.char)).toEqual(['😺']);
	});

	it('searches in the UI, system and English languages that have names', () => {
		expect(searchLocales('en', 'ru-RU')).toEqual(['en', 'ru']);
		expect(searchLocales('ru', 'ru_RU')).toEqual(['ru', 'en']);
		expect(searchLocales('en', 'de-DE')).toEqual(['en']);
		expect(searchLocales('ru', 'en-US')).toEqual(['ru', 'en']);
	});

	it('applies a skin tone only where the emoji has one', () => {
		const set = parseEmojiSet(raw, names);
		const [smile] = set.groups[0].items;
		const [thumb] = set.groups[1].items;
		expect(withTone(thumb, 0)).toBe('👍');
		expect(withTone(thumb, 3)).toBe('👍🏽');
		expect(withTone(smile, 3)).toBe('😀');
	});
});

describe('preferences', () => {
	it('keeps recent emoji unique, newest first, bounded', () => {
		expect(pushRecent(['😀', '👍'], '👍')).toEqual(['👍', '😀']);
		const many = Array.from({ length: RECENT_MAX }, (_, i) => String(i));
		expect(pushRecent(many, 'x')).toHaveLength(RECENT_MAX);
		expect(parseRecent('😀 👍🏽  ❤️')).toEqual(['😀', '👍🏽', '❤️']);
		expect(parseRecent(null)).toEqual([]);
	});

	it('reads the tone, falling back to the default', () => {
		expect(parseTone('3')).toBe(3);
		for (const bad of [null, '', '9', '-1', '1.5', 'x']) expect(parseTone(bad)).toBe(0);
	});
});

describe('loader', () => {
	it('fetches once per language list, adds search languages, retries after a failure', async () => {
		const get = vi.fn((path: string): Promise<unknown> => {
			if (path === '/emoji/emoji.json') return Promise.resolve(raw);
			if (path === '/emoji/names.ru.json')
				return Promise.resolve(['улыбка|', 'кот|', 'класс|']);
			if (path === '/emoji/names.en.json') return Promise.resolve(names);
			return Promise.reject(new Error(path));
		});
		const load = createEmojiLoader(get);
		const ru = await load(['ru']);
		expect(ru.groups[0].items[0].label).toBe('улыбка');
		await load(['ru']);
		expect(get).toHaveBeenCalledTimes(2);
		// English labels, Russian names searchable too.
		const both = await load(['en', 'ru']);
		expect(both.groups[0].items[0].label).toBe('grinning face');
		expect(searchEmoji(both, 'кот').map((e) => e.char)).toEqual(['😺']);
		expect((await load([])).groups[0].items[0].label).toBe('grinning face');

		let fail = true;
		const flaky = createEmojiLoader((path) =>
			fail
				? Promise.reject(new Error('offline'))
				: Promise.resolve(path.endsWith('emoji.json') ? raw : names)
		);
		await expect(flaky(['en'])).rejects.toThrow('offline');
		fail = false;
		expect((await flaky(['en'])).groups).toHaveLength(2);
	});
});
