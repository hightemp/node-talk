import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildManifest, channelsFor, platformsFrom } from '../update-manifest.mjs';

const BASE = 'https://github.com/o/node-talk/releases/download/v1.2.0';
const assets = [
	{ name: 'NodeTalk_1.2.0_amd64.AppImage', signature: 'sig-linux' },
	{ name: 'NodeTalk_1.2.0_aarch64.AppImage', signature: 'sig-linux-arm' },
	{ name: 'NodeTalk_1.2.0_amd64.deb' },
	{ name: 'NodeTalk_1.2.0_universal.app.tar.gz', signature: 'sig-mac' },
	{ name: 'NodeTalk_1.2.0_universal.dmg' },
	{ name: 'NodeTalk_1.2.0_x64-setup.exe', signature: 'sig-nsis' },
	{ name: 'NodeTalk_1.2.0_x64_en-US.msi', signature: 'sig-msi' },
	{ name: 'NodeTalk_1.2.0_arm64-setup.exe', signature: 'sig-nsis-arm' },
	{ name: 'NodeTalk_1.2.0_x64_portable.zip' },
	{ name: 'NodeTalk_1.2.0_universal.apk', signature: 'sig-apk', sha256: 'AB12', versionCode: 1020099 }
];

test('platforms map release assets to Tauri targets (T-1211)', () => {
	const p = platformsFrom(assets, BASE);
	assert.deepEqual(p['linux-x86_64'], { signature: 'sig-linux', url: `${BASE}/NodeTalk_1.2.0_amd64.AppImage` });
	assert.equal(p['linux-aarch64'].signature, 'sig-linux-arm');
	assert.equal(p['darwin-x86_64'].url, `${BASE}/NodeTalk_1.2.0_universal.app.tar.gz`);
	assert.equal(p['darwin-aarch64'].signature, 'sig-mac');
	assert.equal(p['windows-x86_64'].signature, 'sig-nsis', 'NSIS is the default on Windows');
	assert.equal(p['windows-x86_64-nsis'].signature, 'sig-nsis');
	assert.equal(p['windows-x86_64-msi'].signature, 'sig-msi');
	assert.equal(p['windows-aarch64'].signature, 'sig-nsis-arm');
	assert.equal(Object.keys(p).length, 9, 'deb, dmg, zip and unsigned files are not updater assets');
});

test('a manifest carries the release, the APK and the extra fields', () => {
	const m = buildManifest({
		version: 'v1.2.0',
		notes: 'Fixes',
		pubDate: '2026-11-28T12:00:00Z',
		baseUrl: BASE,
		assets,
		notesUrl: 'https://github.com/o/node-talk/releases/tag/v1.2.0',
		minFrom: '1.0.0',
		critical: false
	});
	assert.equal(m.version, '1.2.0');
	assert.equal(m.notes, 'Fixes');
	assert.equal(m.pub_date, '2026-11-28T12:00:00Z');
	assert.equal(m.min_from, '1.0.0');
	assert.equal(m.critical, false);
	assert.deepEqual(m.android, {
		url: `${BASE}/NodeTalk_1.2.0_universal.apk`,
		sha256: 'ab12',
		signature: 'sig-apk',
		version_code: 1020099
	});
	assert.equal(m.notes_url, 'https://github.com/o/node-talk/releases/tag/v1.2.0');
	assert.ok(!('next_key' in m));
});

test('a manifest with nothing to install is refused', () => {
	assert.throws(() => buildManifest({ version: '1.0.0', notes: '', baseUrl: BASE, assets: [] }), /no signed/);
});

test('releases go to beta; only stable versions also go to stable', () => {
	assert.deepEqual(channelsFor('1.2.0'), ['stable', 'beta']);
	assert.deepEqual(channelsFor('v1.3.0-rc.1'), ['beta']);
	assert.deepEqual(channelsFor('1.3.0-alpha.2'), ['beta']);
});

test('offline packages carry one artifact and a manifest naming it (T-1209)', async () => {
	const { packageContents } = await import('../update-manifest.mjs');
	const m = buildManifest({ version: '1.2.0', notes: 'n', baseUrl: BASE, assets });
	const packs = packageContents(m);
	const names = packs.map((p) => p.name).sort();
	assert.deepEqual(names, [
		'NodeTalk_1.2.0_android.ntupdate',
		'NodeTalk_1.2.0_linux-aarch64.ntupdate',
		'NodeTalk_1.2.0_linux-x86_64.ntupdate',
		'NodeTalk_1.2.0_macos-universal.ntupdate',
		'NodeTalk_1.2.0_windows-aarch64.ntupdate',
		'NodeTalk_1.2.0_windows-x86_64.ntupdate'
	]);
	const win = packs.find((p) => p.name.includes('windows-x86_64'));
	assert.deepEqual(win.files, ['NodeTalk_1.2.0_x64-setup.exe', 'NodeTalk_1.2.0_x64_en-US.msi']);
	assert.equal(win.manifest.platforms['windows-x86_64-nsis'].url, 'NodeTalk_1.2.0_x64-setup.exe');
	assert.equal(win.manifest.platforms['windows-x86_64-msi'].url, 'NodeTalk_1.2.0_x64_en-US.msi');
	assert.ok(!('linux-x86_64' in win.manifest.platforms));
	assert.ok(!('android' in win.manifest));
	const apk = packs.find((p) => p.name.includes('android'));
	assert.deepEqual(apk.files, ['NodeTalk_1.2.0_universal.apk']);
	assert.equal(apk.manifest.android.url, 'NodeTalk_1.2.0_universal.apk');
	assert.deepEqual(apk.manifest.platforms, {});
	const mac = packs.find((p) => p.name.includes('macos'));
	assert.deepEqual(Object.keys(mac.manifest.platforms).sort(), ['darwin-aarch64', 'darwin-x86_64']);
});
