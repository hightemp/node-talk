#!/usr/bin/env node
// FR-L4: UI styles use logical properties so a future RTL language needs
// no layout rewrite. Flags physical left/right properties and values.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const RULES = [
	[/\b(margin|padding|border)-(left|right)\b/, 'use *-inline-start / *-inline-end'],
	[/(^|[\s;{])(left|right)\s*:/, 'use inset-inline-start / inset-inline-end'],
	[/\btext-align\s*:\s*(left|right)\b/, 'use text-align: start / end'],
	[/\bfloat\s*:\s*(left|right)\b/, 'use float: inline-start / inline-end'],
	[/\bborder-(top|bottom)-(left|right)-radius\b/, 'use border-start-start-radius etc.']
];

/** Returns problems for one file's text (CSS or a .svelte file). */
export function checkCss(text, file = 'input') {
	const css = file.endsWith('.svelte') ? [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n') : text;
	const problems = [];
	css.split('\n').forEach((line, i) => {
		if (line.includes('logical-ok')) return;
		for (const [re, hint] of RULES) if (re.test(line)) problems.push(`${file}:${i + 1}: ${line.trim()} — ${hint}`);
	});
	return problems;
}

function files(dir, out = []) {
	for (const name of readdirSync(dir)) {
		const p = join(dir, name);
		if (statSync(p).isDirectory()) files(p, out);
		else if (name.endsWith('.css') || name.endsWith('.svelte')) out.push(p);
	}
	return out;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const root = resolve(fileURLToPath(import.meta.url), '../..');
	const problems = files(join(root, 'ui/src')).flatMap((f) => checkCss(readFileSync(f, 'utf8'), relative(root, f)));
	for (const p of problems) console.error(p);
	if (problems.length) process.exit(1);
	console.log('css: logical properties OK');
}
