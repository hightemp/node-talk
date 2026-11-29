#!/usr/bin/env node
// UI bundle size budget (T-1302): gzipped JS and CSS of ui/build and the
// largest chunk. The WebView loads the bundle from disk, so the budget is
// about parse and start time, not download. Run after `pnpm --filter ui build`.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

export const BUDGET = { jsGzip: 340 * 1024, cssGzip: 20 * 1024, chunkGzip: 130 * 1024 };

function* files(dir) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		if (statSync(p).isDirectory()) yield* files(p);
		else yield p;
	}
}

export function measure(dir) {
	const m = { jsFiles: 0, jsGzip: 0, cssGzip: 0, largest: { file: '', gzip: 0 } };
	for (const p of files(dir)) {
		const isJs = p.endsWith('.js');
		if (!isJs && !p.endsWith('.css')) continue;
		const gz = gzipSync(readFileSync(p), { level: 9 }).length;
		if (isJs) {
			m.jsFiles++;
			m.jsGzip += gz;
			if (gz > m.largest.gzip) m.largest = { file: relative(dir, p), gzip: gz };
		} else m.cssGzip += gz;
	}
	return m;
}

export function checkBudget(m, budget = BUDGET) {
	const out = [];
	const kb = (n) => `${(n / 1024).toFixed(0)} KB`;
	if (m.jsGzip > budget.jsGzip) out.push(`JS ${kb(m.jsGzip)} > ${kb(budget.jsGzip)}`);
	if (m.cssGzip > budget.cssGzip) out.push(`CSS ${kb(m.cssGzip)} > ${kb(budget.cssGzip)}`);
	if (m.largest.gzip > budget.chunkGzip)
		out.push(`chunk ${m.largest.file} ${kb(m.largest.gzip)} > ${kb(budget.chunkGzip)}`);
	return out;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const dir = process.argv[2] ?? join(fileURLToPath(new URL('..', import.meta.url)), 'ui', 'build');
	const m = measure(dir);
	const kb = (n) => (n / 1024).toFixed(0);
	console.log(
		`ui bundle (gzip): JS ${kb(m.jsGzip)} KB in ${m.jsFiles} files, CSS ${kb(m.cssGzip)} KB, largest ${m.largest.file} ${kb(m.largest.gzip)} KB`
	);
	const over = checkBudget(m);
	for (const line of over) console.error(`over budget: ${line}`);
	process.exit(over.length ? 1 : 0);
}
