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

test('androidVersionCode orders pre-releases below the release (T-1204)', async () => {
	const { androidVersionCode } = await import('../set-version.mjs');
	assert.equal(androidVersionCode('1.0.0-alpha.0'), 1_000_000);
	assert.equal(androidVersionCode('1.0.0-alpha.2'), 1_000_002);
	assert.equal(androidVersionCode('1.0.0-beta.1'), 1_000_031);
	assert.equal(androidVersionCode('1.0.0-rc.3'), 1_000_063);
	assert.equal(androidVersionCode('1.0.0'), 1_000_099);
	assert.equal(androidVersionCode('1.2.3'), 1_020_399);
	const order = ['1.0.0-alpha.9', '1.0.0-beta.0', '1.0.0-rc.1', '1.0.0', '1.0.1-alpha.0', '1.1.0'];
	const codes = order.map(androidVersionCode);
	assert.deepEqual([...codes].sort((a, b) => a - b), codes);
	assert.throws(() => androidVersionCode('1.0.0-alpha.30'), /pre-release/);
	assert.throws(() => androidVersionCode('1.0.0-dev.1'), /pre-release/);
	assert.throws(() => androidVersionCode('1.100.0'), /range/);
});

test('setVersion writes the Android versionCode', () => {
	const root = fixture();
	setVersion(root, 'v1.0.0-rc.2');
	const conf = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8'));
	assert.equal(conf.bundle.android.versionCode, 1_000_062);
});
