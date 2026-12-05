#!/usr/bin/env node
// Emoji picker data (T-1403) from emojibase-data (MIT): every RGI emoji up
// to MAX_VERSION in its Unicode group, with skin tone variants, and names
// and keywords per UI language. Written to ui/static/emoji/ and fetched
// when the picker first opens, so the start bundle does not grow.
//
//   node scripts/emoji-data.mjs          write the files
//   node scripts/emoji-data.mjs --check  fail if they are out of date
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Newest emoji version that common system fonts draw (Noto, Android 15). */
export const MAX_VERSION = 15.1;
export const LOCALES = ['en', 'ru'];
/** Unicode group ids in picker order; 2 (components) is not offered. */
export const GROUPS = [
	[0, 'smileys'],
	[1, 'people'],
	[3, 'animals'],
	[4, 'food'],
	[5, 'travel'],
	[6, 'activities'],
	[7, 'objects'],
	[8, 'symbols'],
	[9, 'flags']
];
const TONES = ['1F3FB', '1F3FC', '1F3FD', '1F3FE', '1F3FF'];

/** The five single-tone variants of `entry`, light to dark, or undefined. */
export function skinTones(entry) {
	if (!entry.skins) return undefined;
	const out = TONES.map((tone) => {
		const s = entry.skins.find((v) => {
			const mods = v.hexcode.split('-').filter((c) => TONES.includes(c));
			return mods.length > 0 && mods.every((m) => m === tone);
		});
		return s?.unicode;
	});
	return out.every(Boolean) ? out : undefined;
}

/**
 * `compact` per locale (same emoji, localized labels and tags) and the
 * English `data.json` for versions → `{ emoji, names: { [locale] } }`.
 * `emoji.groups[i].items` are `[unicode]` or `[unicode, tones]`;
 * `names[locale]` lists `"label|tag tag"` in the same flattened order.
 */
export function build(compact, versions) {
	const ok = (e) => e.group !== undefined && (versions.get(e.hexcode) ?? Infinity) <= MAX_VERSION;
	const base = compact[LOCALES[0]].filter(ok).sort((a, b) => a.order - b.order);
	const groups = GROUPS.map(([gid, id]) => ({
		id,
		items: base
			.filter((e) => e.group === gid)
			.map((e) => {
				const tones = skinTones(e);
				return tones ? [e.unicode, tones] : [e.unicode];
			})
	}));
	const order = groups.flatMap((g) => g.items.map(([u]) => u));
	const names = {};
	for (const loc of LOCALES) {
		const by = new Map(compact[loc].map((e) => [e.unicode, e]));
		names[loc] = order.map((u) => {
			const e = by.get(u);
			return `${e?.label ?? ''}|${(e?.tags ?? []).join(' ')}`;
		});
	}
	return { emoji: { version: MAX_VERSION, groups }, names };
}

function read(dir, path) {
	return JSON.parse(readFileSync(join(dir, path), 'utf8'));
}

function main() {
	const root = fileURLToPath(new URL('..', import.meta.url));
	const src = join(root, 'ui/node_modules/emojibase-data');
	const out = join(root, 'ui/static/emoji');
	const compact = Object.fromEntries(LOCALES.map((l) => [l, read(src, `${l}/compact.json`)]));
	const versions = new Map(read(src, 'en/data.json').map((e) => [e.hexcode, e.version]));
	const { emoji, names } = build(compact, versions);
	const files = { 'emoji.json': emoji };
	for (const l of LOCALES) files[`names.${l}.json`] = names[l];
	const check = process.argv.includes('--check');
	const stale = [];
	if (!check) mkdirSync(out, { recursive: true });
	for (const [name, data] of Object.entries(files)) {
		const text = JSON.stringify(data) + '\n';
		const p = join(out, name);
		if (check) {
			if (!existsSync(p) || readFileSync(p, 'utf8') !== text) stale.push(name);
		} else writeFileSync(p, text);
	}
	if (stale.length) {
		console.error(`ui/static/emoji is out of date (${stale.join(', ')}): run pnpm emoji:data`);
		process.exit(1);
	}
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
