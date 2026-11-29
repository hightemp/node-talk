#!/usr/bin/env node
// Release notes for a tag (release.yml): the version's CHANGELOG.md
// section, or null. The heading must name exactly that version, so
// `1.0.0` does not also take the `1.0.0-alpha.*` sections below it.
//
//   node scripts/release-notes.mjs 1.2.3 [CHANGELOG.md]   # prints the section, exit 1 if none
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export function changelogSection(text, version) {
	const lines = text.split('\n');
	const heading = /^## \[?([^\]\s]+)\]?(?:\s|$)/;
	const start = lines.findIndex((l) => heading.exec(l)?.[1] === version);
	if (start < 0) return null;
	const rest = lines.slice(start + 1);
	const end = rest.findIndex((l) => l.startsWith('## '));
	return (end < 0 ? rest : rest.slice(0, end)).join('\n').trim();
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
	const [version, file = 'CHANGELOG.md'] = process.argv.slice(2);
	const section = changelogSection(readFileSync(file, 'utf8'), version);
	if (section === null) process.exit(1);
	process.stdout.write(section + '\n');
}
