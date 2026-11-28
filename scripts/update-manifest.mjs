#!/usr/bin/env node
// Builds the update manifests (T-1211, PRD §5.12 FR-UP2) from the signed
// release assets: the Tauri updater format plus min_from, critical,
// notes_url and android. Release CI runs it; the client parser checks the
// output (nodetalk-cli --check-manifest).
//
//   node scripts/update-manifest.mjs <assets-dir> <tag> <notes-file> <out-dir>
//
// `<assets-dir>` holds the release files and their `.sig` files (Tauri
// signer output). Writes `<out-dir>/<channel>.json` for each channel the
// version belongs to.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { androidVersionCode, normalizeTag } from './set-version.mjs';

/** Asset name → the Tauri targets it updates. */
const TARGETS = [
	[/_amd64\.AppImage$/, ['linux-x86_64']],
	[/_aarch64\.AppImage$/, ['linux-aarch64']],
	[/_universal\.app\.tar\.gz$/, ['darwin-x86_64', 'darwin-aarch64']],
	[/_x64-setup\.exe$/, ['windows-x86_64', 'windows-x86_64-nsis']],
	[/_x64_[a-zA-Z-]+\.msi$/, ['windows-x86_64-msi']],
	[/_arm64-setup\.exe$/, ['windows-aarch64', 'windows-aarch64-nsis']],
	[/_arm64_[a-zA-Z-]+\.msi$/, ['windows-aarch64-msi']]
];

export function platformsFrom(assets, baseUrl) {
	const platforms = {};
	for (const a of assets) {
		if (!a.signature) continue;
		const hit = TARGETS.find(([re]) => re.test(a.name));
		if (!hit) continue;
		for (const target of hit[1])
			platforms[target] = { signature: a.signature, url: `${baseUrl}/${a.name}` };
	}
	return platforms;
}

/** Stable versions are offered on both channels, pre-releases on beta. */
export function channelsFor(version) {
	return normalizeTag(version).includes('-') ? ['beta'] : ['stable', 'beta'];
}

export function buildManifest({ version, notes, pubDate, baseUrl, assets, notesUrl, minFrom, critical }) {
	const v = normalizeTag(version);
	const platforms = platformsFrom(assets, baseUrl);
	const apk = assets.find((a) => a.name.endsWith('_universal.apk') && a.signature && a.sha256);
	if (!Object.keys(platforms).length && !apk) throw new Error('no signed update assets found');
	const m = {
		version: v,
		notes: notes ?? '',
		pub_date: pubDate ?? new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
		platforms
	};
	if (minFrom) m.min_from = normalizeTag(minFrom);
	m.critical = Boolean(critical);
	if (notesUrl) m.notes_url = notesUrl;
	if (apk)
		m.android = {
			url: `${baseUrl}/${apk.name}`,
			sha256: apk.sha256.toLowerCase(),
			signature: apk.signature,
			version_code: apk.versionCode ?? androidVersionCode(v)
		};
	return m;
}

/** Offline package per device kind: name → the manifest targets it holds. */
const PACKAGES = {
	'linux-x86_64': ['linux-x86_64'],
	'linux-aarch64': ['linux-aarch64'],
	'macos-universal': ['darwin-x86_64', 'darwin-aarch64'],
	'windows-x86_64': ['windows-x86_64', 'windows-x86_64-nsis', 'windows-x86_64-msi'],
	'windows-aarch64': ['windows-aarch64', 'windows-aarch64-nsis', 'windows-aarch64-msi']
};

const basename = (url) => url.slice(url.lastIndexOf('/') + 1);

/**
 * The `.ntupdate` packages (T-1209, FR-UP9) for a manifest: each holds the
 * artifacts for one device kind and a manifest whose URLs name them.
 */
export function packageContents(manifest) {
	const packs = [];
	const head = { ...manifest };
	delete head.android;
	for (const [kind, targets] of Object.entries(PACKAGES)) {
		const platforms = {};
		for (const t of targets)
			if (manifest.platforms[t])
				platforms[t] = { ...manifest.platforms[t], url: basename(manifest.platforms[t].url) };
		if (!Object.keys(platforms).length) continue;
		packs.push({
			name: `NodeTalk_${manifest.version}_${kind}.ntupdate`,
			manifest: { ...head, platforms },
			files: [...new Set(Object.values(platforms).map((p) => p.url))].sort()
		});
	}
	if (manifest.android) {
		const url = basename(manifest.android.url);
		packs.push({
			name: `NodeTalk_${manifest.version}_android.ntupdate`,
			manifest: { ...head, platforms: {}, android: { ...manifest.android, url } },
			files: [url]
		});
	}
	return packs;
}

/** Reads `<dir>`: every file plus its `.sig`; APKs get a SHA-256. */
export function readAssets(dir) {
	const names = readdirSync(dir).filter((n) => !n.endsWith('.sig'));
	return names.map((name) => {
		const sigPath = join(dir, `${name}.sig`);
		const asset = { name };
		if (existsSync(sigPath)) asset.signature = readFileSync(sigPath, 'utf8').trim();
		if (name.endsWith('.apk'))
			asset.sha256 = createHash('sha256').update(readFileSync(join(dir, name))).digest('hex');
		return asset;
	});
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const [dir, tag, notesFile, out] = process.argv.slice(2);
	if (!out) {
		console.error('usage: update-manifest.mjs <assets-dir> <tag> <notes-file> <out-dir>');
		process.exit(2);
	}
	const repo = process.env.GITHUB_REPOSITORY ?? 'hightemp/node-talk';
	const manifest = buildManifest({
		version: tag,
		notes: existsSync(notesFile) ? readFileSync(notesFile, 'utf8').trim() : '',
		baseUrl: `https://github.com/${repo}/releases/download/${tag}`,
		assets: readAssets(dir),
		notesUrl: `https://github.com/${repo}/releases/tag/${tag}`,
		minFrom: process.env.UPDATE_MIN_FROM || undefined,
		critical: process.env.UPDATE_CRITICAL === '1'
	});
	mkdirSync(out, { recursive: true });
	// Staging folders for the offline packages; CI zips each one.
	for (const pack of packageContents(manifest)) {
		const stage = join(out, 'packages', pack.name);
		mkdirSync(stage, { recursive: true });
		writeFileSync(join(stage, 'manifest.json'), JSON.stringify(pack.manifest, null, 2) + '\n');
		writeFileSync(join(stage, 'files.txt'), pack.files.map((f) => join(resolve(dir), f)).join('\n') + '\n');
	}
	for (const channel of channelsFor(tag)) {
		writeFileSync(join(out, `${channel}.json`), JSON.stringify(manifest, null, 2) + '\n');
		console.log(`wrote ${channel}.json for ${manifest.version}`);
	}
}
