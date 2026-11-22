import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setVersion, readVersions, normalizeTag } from '../set-version.mjs';

function fixture(version = '1.0.0-alpha.0') {
	const root = mkdtempSync(join(tmpdir(), 'nt-version-'));
	writeFileSync(join(root, 'Cargo.toml'), `[workspace]\n\n[workspace.package]\nversion = "${version}"\nedition = "2024"\n`);
	mkdirSync(join(root, 'src-tauri'));
	writeFileSync(join(root, 'src-tauri/tauri.conf.json'), JSON.stringify({ productName: 'NodeTalk', version }, null, 2) + '\n');
	mkdirSync(join(root, 'ui'));
	writeFileSync(join(root, 'ui/package.json'), JSON.stringify({ name: 'ui', version }, null, '\t') + '\n');
	return root;
}

test('normalizeTag strips a leading v and validates semver', () => {
	assert.equal(normalizeTag('v1.2.3'), '1.2.3');
	assert.equal(normalizeTag('1.0.0-beta.2'), '1.0.0-beta.2');
	assert.throws(() => normalizeTag('v1.2'), /semver/);
});

test('readVersions reports the version of every manifest', () => {
	const root = fixture('1.0.0-alpha.0');
	assert.deepEqual(readVersions(root), {
		'Cargo.toml': '1.0.0-alpha.0',
		'src-tauri/tauri.conf.json': '1.0.0-alpha.0',
		'ui/package.json': '1.0.0-alpha.0'
	});
});

test('setVersion rewrites all manifests and keeps other content', () => {
	const root = fixture();
	setVersion(root, 'v1.0.0-beta.1');
	for (const v of Object.values(readVersions(root))) assert.equal(v, '1.0.0-beta.1');
	assert.match(readFileSync(join(root, 'Cargo.toml'), 'utf8'), /edition = "2024"/);
	assert.equal(JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).productName, 'NodeTalk');
});
