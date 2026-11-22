#!/usr/bin/env node
// Keeps the application version identical in every manifest (T-407).
//
//   node scripts/set-version.mjs v1.2.3      # write version (tag or bare semver)
//   node scripts/set-version.mjs --check v1.2.3   # fail if any manifest differs
//   node scripts/set-version.mjs --check     # fail if manifests disagree
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const CARGO_VERSION = /(\[workspace\.package\][^[]*?\nversion\s*=\s*")([^"]+)(")/;

export function normalizeTag(tag) {
	const v = String(tag).replace(/^v/, '');
	if (!SEMVER.test(v)) throw new Error(`not a semver version: ${tag}`);
	return v;
}

const json = (file) => ({
	read: (root) => JSON.parse(readFileSync(join(root, file), 'utf8')).version,
	write: (root, v) => {
		const path = join(root, file);
		const text = readFileSync(path, 'utf8');
		const indent = /^\{\n(\s+)/.exec(text)?.[1] ?? '\t';
		const data = JSON.parse(text);
		data.version = v;
		writeFileSync(path, JSON.stringify(data, null, indent) + '\n');
	}
});

const MANIFESTS = {
	'Cargo.toml': {
		read: (root) => {
			const m = CARGO_VERSION.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8'));
			if (!m) throw new Error('Cargo.toml: [workspace.package] version not found');
			return m[2];
		},
		write: (root, v) => {
			const path = join(root, 'Cargo.toml');
			writeFileSync(path, readFileSync(path, 'utf8').replace(CARGO_VERSION, `$1${v}$3`));
		}
	},
	'src-tauri/tauri.conf.json': json('src-tauri/tauri.conf.json'),
	'ui/package.json': json('ui/package.json')
};

export function readVersions(root) {
	return Object.fromEntries(Object.entries(MANIFESTS).map(([f, m]) => [f, m.read(root)]));
}

export function setVersion(root, tag) {
	const v = normalizeTag(tag);
	for (const m of Object.values(MANIFESTS)) m.write(root, v);
	return v;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const root = resolve(fileURLToPath(import.meta.url), '../..');
	const args = process.argv.slice(2);
	if (args[0] === '--check') {
		const versions = readVersions(root);
		const expected = args[1] ? normalizeTag(args[1]) : Object.values(versions)[0];
		const bad = Object.entries(versions).filter(([, v]) => v !== expected);
		for (const [f, v] of bad) console.error(`${f}: ${v} (expected ${expected})`);
		if (bad.length) process.exit(1);
		console.log(`all manifests at ${expected}`);
	} else if (args[0]) {
		console.log(`version set to ${setVersion(root, args[0])}`);
	} else {
		console.error('usage: set-version.mjs [--check] [vX.Y.Z]');
		process.exit(2);
	}
}
