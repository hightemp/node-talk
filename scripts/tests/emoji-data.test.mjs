import { test } from 'node:test';
import assert from 'node:assert/strict';
import { build, skinTones, MAX_VERSION } from '../emoji-data.mjs';

const tone = (base, hex, mods) =>
	mods.map((m) => ({ hexcode: `${hex}-${m}`, unicode: `${base}${m}` }));
const MODS = ['1F3FB', '1F3FC', '1F3FD', '1F3FE', '1F3FF'];

test('skin tones are the five single-tone variants, light to dark', () => {
	const wave = { hexcode: '1F44B', unicode: '👋', skins: tone('👋', '1F44B', MODS) };
	assert.deepEqual(
		skinTones(wave),
		MODS.map((m) => `👋${m}`)
	);
	assert.equal(skinTones({ hexcode: '1F600', unicode: '😀' }), undefined);
});

test('mixed-tone combinations are skipped, uniform ones kept', () => {
	const skins = [
		...MODS.map((m, i) => ({
			hexcode: `1F91D-${m}-200D-${MODS[(i + 1) % 5]}`,
			unicode: `mix${m}`
		})),
		...MODS.map((m) => ({ hexcode: `1F91D-${m}-200D-${m}`, unicode: `same${m}` }))
	];
	assert.deepEqual(
		skinTones({ hexcode: '1F91D', unicode: '🤝', skins }),
		MODS.map((m) => `same${m}`)
	);
});

test('groups in picker order, components and newer emoji left out, names per locale', () => {
	const en = [
		{ hexcode: 'A', unicode: 'a', group: 3, order: 3, label: 'cat', tags: ['pet'] },
		{ hexcode: 'B', unicode: 'b', group: 0, order: 1, label: 'smile', tags: ['happy', 'joy'] },
		{ hexcode: 'C', unicode: 'c', group: 2, order: 2, label: 'tone', tags: [] },
		{ hexcode: 'D', unicode: 'd', group: 0, order: 4, label: 'new', tags: [] },
		{ hexcode: 'E', unicode: 'e', label: 'regional A' }
	];
	const ru = [
		{ hexcode: 'A', unicode: 'a', group: 3, order: 3, label: 'кот', tags: ['питомец'] },
		{ hexcode: 'B', unicode: 'b', group: 0, order: 1, label: 'улыбка', tags: ['радость'] }
	];
	const versions = new Map([
		['A', 1],
		['B', 1],
		['C', 1],
		['D', MAX_VERSION + 1]
	]);
	const { emoji, names } = build({ en, ru }, versions);
	const ids = emoji.groups.map((g) => g.id);
	assert.deepEqual(ids, [
		'smileys',
		'people',
		'animals',
		'food',
		'travel',
		'activities',
		'objects',
		'symbols',
		'flags'
	]);
	assert.deepEqual(emoji.groups[0].items, [['b']]);
	assert.deepEqual(emoji.groups[2].items, [['a']]);
	assert.equal(emoji.groups.flatMap((g) => g.items).length, 2);
	assert.deepEqual(names.en, ['smile|happy joy', 'cat|pet']);
	assert.deepEqual(names.ru, ['улыбка|радость', 'кот|питомец']);
});
