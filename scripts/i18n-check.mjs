#!/usr/bin/env node
// Catalog completeness check for ui/messages (T-708, FR-L7): every
// locale has every English key, no unknown keys, matching placeholders,
// all CLDR plural forms of the locale, and no unused English keys.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const placeholders = (s) => [...new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))].sort().join(',');
const forms = (v) => (typeof v === 'string' ? { other: v } : v);

/** Returns a list of human-readable problems (empty = OK). */
export function checkCatalogs(catalogs, sourceText) {
	const problems = [];
	const en = catalogs.en;
	for (const [locale, cat] of Object.entries(catalogs)) {
		if (locale === 'en') continue;
		for (const key of Object.keys(en)) if (!(key in cat)) problems.push(`${locale}: missing key "${key}"`);
		for (const key of Object.keys(cat)) if (!(key in en)) problems.push(`${locale}: unknown key "${key}"`);
		const categories = new Intl.PluralRules(locale).resolvedOptions().pluralCategories;
		for (const [key, value] of Object.entries(cat)) {
			if (!(key in en)) continue;
			const expected = placeholders(Object.values(forms(en[key])).join(' '));
			const actual = placeholders(Object.values(forms(value)).join(' '));
			if (expected !== actual) problems.push(`${locale}.${key}: placeholders {${actual}} != {${expected}}`);
			if (typeof en[key] === 'object') {
				const missing = categories.filter((c) => !(c in forms(value)));
				if (missing.length) problems.push(`${locale}.${key}: missing plural forms ${missing.join(', ')}`);
			}
		}
	}
	for (const key of Object.keys(en)) {
		if (!sourceText.includes(key)) problems.push(`unused key "${key}"`);
	}
	return problems;
}

function sources(dir, exts, out = []) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		if (name === 'node_modules' || name === 'target' || name.startsWith('.')) continue;
		if (statSync(p).isDirectory()) sources(p, exts, out);
		else if (exts.some((e) => name.endsWith(e)) && !name.includes('.spec.')) out.push(readFileSync(p, 'utf8'));
	}
	return out;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const root = resolve(fileURLToPath(import.meta.url), '../..');
	const dir = join(root, 'ui/messages');
	const catalogs = Object.fromEntries(
		readdirSync(dir)
			.filter((f) => f.endsWith('.json'))
			.map((f) => [f.replace('.json', ''), JSON.parse(readFileSync(join(dir, f), 'utf8'))])
	);
	const text = [...sources(join(root, 'ui/src'), ['.ts', '.svelte']), ...sources(join(root, 'src-tauri/src'), ['.rs'])].join('\n');
	const problems = checkCatalogs(catalogs, text);
	for (const p of problems) console.error(p);
	if (problems.length) process.exit(1);
	console.log(`i18n: ${Object.keys(catalogs).length} catalogs OK`);
}
