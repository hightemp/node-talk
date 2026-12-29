// T-1304: end-to-end through the real app (Tauri + core + UI) driven by
// tauri-driver, with a headless nodetalk-cli peer on loopback. Run with
// `make test-app-e2e` (scripts/app-e2e.sh sets up an isolated profile,
// Xvfb and the drivers).
import { after, before, describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, openSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Session } from './webdriver.mjs';

const BIN = process.env.NODETALK_BIN;
const CLI = process.env.NODETALK_CLI;
const TMP = process.env.E2E_TMP;
const DRIVER = process.env.WEBDRIVER_URL ?? 'http://127.0.0.1:4444';
const CLI_PORT = 47123;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The headless peer: trusts the app, echoes texts, takes files. */
function startCli(extra = [], tag = 'cli') {
	mkdirSync(join(TMP, 'cli'), { recursive: true });
	const out = openSync(join(TMP, `${tag}.log`), 'a');
	const args = [
		'--data', join(TMP, 'cli'),
		'--nick', 'cli-peer',
		'--no-lan',
		'--listen', `127.0.0.1:${CLI_PORT}`,
		'--auto-trust', '--echo', '--accept-files',
		...extra
	];
	return spawn(CLI, args, { stdio: ['ignore', out, out] });
}

async function stop(child) {
	if (!child || child.exitCode !== null) return;
	child.kill('SIGTERM');
	await new Promise((r) => child.once('exit', r));
}

describe('NodeTalk app', { timeout: 180_000 }, () => {
	let s;
	let cli;

	before(async () => {
		assert.ok(BIN && existsSync(BIN), `app binary: ${BIN}`);
		assert.ok(CLI && existsSync(CLI), `cli binary: ${CLI}`);
		s = await Session.start(DRIVER, { 'tauri:options': { application: BIN } });
	});

	after(async () => {
		await stop(cli);
		await s?.close().catch(() => {});
	});

	test('first start: the onboarding wizard sets the name', async () => {
		await s.find('text', 'Welcome to NodeTalk', { timeout: 30_000 });
		await (await s.find('button', 'Next')).click();
		await s.find('text', 'What should others call you?');
		const name = await s.find('textbox', '');
		await name.clear();
		await name.type('e2e-desk');
		while (!(await s.exec('return !!document.querySelector("nav")'))) {
			const start = await s.exec(
				'return [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "Start") || null'
			);
			if (start) {
				await start.click();
				break;
			}
			await (await s.find('button', 'Next')).click();
		}
		await s.find('button', 'Settings');
		const me = await s.invoke('identity');
		assert.equal(me.nick, 'e2e-desk');
	});

	test('a peer added by IP chats once trusted', async () => {
		cli = startCli();
		await sleep(500);
		await (await s.find('button', 'Add by IP address')).click();
		const address = await s.find('textbox', 'Address');
		await address.type(`127.0.0.1:${CLI_PORT}`);
		await (await s.find('button', 'Connect')).click();
		await (await s.find('button', 'Trust', { timeout: 20_000 })).click();
		await (await s.find('button', 'cli-peer')).click();
		const composer = await s.find('textbox', 'Message to cli-peer');
		await composer.type('hello from e2e');
		await s.keys(''); // Enter
		await s.find('text', 'echo: hello from e2e', { timeout: 20_000 });
	});

	test('a file from the peer is accepted and saved', async () => {
		await stop(cli);
		const net = await s.invoke('network_status');
		const file = join(TMP, 'hello.txt');
		writeFileSync(file, 'NodeTalk e2e file\n');
		cli = startCli(['--connect', `127.0.0.1:${net.tcp_port}`, '--send', file], 'cli2');
		await (await s.find('button', 'Accept', { timeout: 30_000 })).click();
		const saved = join(net.downloads_dir, 'hello.txt');
		const end = Date.now() + 20_000;
		while (!existsSync(saved) && Date.now() < end) await sleep(200);
		assert.equal(readFileSync(saved, 'utf8'), 'NodeTalk e2e file\n');
	});

	test('a folder shared by the app is worked in by the peer (T-1508)', async () => {
		await stop(cli);
		const root = join(TMP, 'app-share');
		mkdirSync(root, { recursive: true });
		writeFileSync(join(root, 'a.txt'), 'from the app\n');
		writeFileSync(join(root, 'old.txt'), 'bye\n');
		const up = join(TMP, 'up.txt');
		writeFileSync(up, 'from the peer\n');
		const peer = (await s.invoke('peers')).find((p) => p.nickname === 'cli-peer');
		assert.ok(peer, 'cli-peer is known');
		await s.invoke('set_setting', { key: 'share.enabled', value: '1' });
		const saved = await s.invoke('save_share', {
			share: {
				id: '',
				name: 'Shared',
				whole_computer: false,
				root,
				trash: false,
				created_at: 0,
				peers: [
					{ peer_id: peer.id, rights: ['list', 'download', 'upload', 'delete'] }
				]
			}
		});
		assert.ok(saved.id, JSON.stringify(saved));
		const net = await s.invoke('network_status');
		cli = startCli(
			[
				'--connect', `127.0.0.1:${net.tcp_port}`,
				'--share-op', 'ls Shared',
				'--share-op', 'get Shared/a.txt',
				'--share-op', `put Shared ${up}`,
				'--share-op', 'rm Shared/old.txt'
			],
			'cli3'
		);
		const end = Date.now() + 30_000;
		const done = () =>
			existsSync(join(TMP, 'cli', 'downloads', 'a.txt')) &&
			existsSync(join(root, 'up.txt')) &&
			!existsSync(join(root, 'old.txt'));
		while (!done() && Date.now() < end) await sleep(200);
		assert.equal(readFileSync(join(TMP, 'cli', 'downloads', 'a.txt'), 'utf8'), 'from the app\n');
		assert.equal(readFileSync(join(root, 'up.txt'), 'utf8'), 'from the peer\n');
		assert.ok(!existsSync(join(root, 'old.txt')), 'old.txt deleted');
	});

	test("Files: a peer's share is opened and a file copied here (T-1508)", async () => {
		await stop(cli);
		const theirs = join(TMP, 'cli-share');
		mkdirSync(theirs, { recursive: true });
		writeFileSync(join(theirs, 'their-file.txt'), 'from their share\n');
		// An 8×6 PNG for the grid's thumbnail (T-1509).
		writeFileSync(
			join(theirs, 'pic.png'),
			Buffer.from(
				'iVBORw0KGgoAAAANSUhEUgAAAAgAAAAGCAIAAABxZ0isAAAAFElEQVR4nGM8EaDBgA0wYRWlkwQAvboBTMC07KMAAAAASUVORK5CYII=',
				'base64'
			)
		);
		const net = await s.invoke('network_status');
		cli = startCli(['--connect', `127.0.0.1:${net.tcp_port}`, '--share', `Team=${theirs}`], 'cli4');
		await (await s.find('button', 'Files')).click();
		const home = (await s.invoke('local_roots'))[0].path;
		// The right pane: pick the peer once (a native select). The CLI
		// opens its share only once it trusts us; until then the pane says
		// so, then reloads by itself on `share_changed` (T-1511).
		await s.waitFor(
			`const sel = document.querySelector('[aria-label="Right pane"] select');
			const opt = sel && [...sel.options].find((o) => o.textContent.trim() === 'cli-peer');
			if (!opt) return false;
			sel.value = opt.value;
			sel.dispatchEvent(new Event('change', { bubbles: true }));
			return true;`,
			[],
			{ timeout: 30_000, what: 'cli-peer in the right pane' }
		);
		await s.waitFor(
			`return [...document.querySelectorAll('[aria-label="Right pane"] [role="option"]')]
				.some((o) => o.textContent.trim().startsWith('Team'));`,
			[],
			{ timeout: 30_000, what: "cli-peer's share appearing without a refresh" }
		);
		const row = (name) =>
			s.waitFor(
				`return [...document.querySelectorAll('[aria-label="Right pane"] [role="option"]')]
					.find((o) => o.textContent.trim().startsWith(arguments[0])) || null;`,
				[name],
				{ timeout: 20_000, what: `row ${name}` }
			);
		await (await row('Team')).click();
		await s.keys('\uE007'); // Enter opens the share
		await (await row('their-file.txt')).click();
		await (await s.find('button', 'Copy to the other pane')).click();
		// The grid shows the picture's thumbnail, made by the CLI (T-1509).
		await s.exec(
			`[...document.querySelectorAll('[aria-label="Right pane"] button')].find((b) => b.getAttribute('aria-label') === 'Grid').click();`
		);
		await s.waitFor(
			`const o = [...document.querySelectorAll('[aria-label="Right pane"] [role="option"]')]
				.find((x) => x.textContent.trim() === 'pic.png');
			return o?.querySelector('img')?.getAttribute('src')?.startsWith('data:image/jpeg') || null;`,
			[],
			{ timeout: 20_000, what: 'the thumbnail of pic.png' }
		);
		const copied = join(home, 'their-file.txt');
		const end = Date.now() + 30_000;
		while (!existsSync(copied) && Date.now() < end) await sleep(200);
		assert.equal(readFileSync(copied, 'utf8'), 'from their share\n');
	});

	test('Files copies between two folders of this device (T-1510)', async () => {
		const home = (await s.invoke('local_roots'))[0].path;
		const src = join(home, 'qa-src');
		const dst = join(home, 'qa-dst');
		mkdirSync(src, { recursive: true });
		mkdirSync(dst, { recursive: true });
		writeFileSync(join(src, 'local-one.txt'), 'copied here\n');
		const go = (pane, path) =>
			s.waitFor(
				`const sel = document.querySelector('[aria-label="${pane}"] select');
				if (!sel) return false;
				sel.value = arguments[0];
				sel.dispatchEvent(new Event('change', { bubbles: true }));
				return true;`,
				[`local:${home}`],
				{ what: `${pane} at home` }
			).then(() => path);
		const row = (pane, name) =>
			s.waitFor(
				`return [...document.querySelectorAll('[aria-label="${pane}"] [role="option"]')]
					.find((o) => o.textContent.trim().startsWith(arguments[0])) || null;`,
				[name],
				{ timeout: 20_000, what: `${pane}: ${name}` }
			);
		await (await s.find('button', 'Files')).click();
		await go('Left pane');
		await go('Right pane');
		await (await row('Left pane', 'qa-src')).click();
		await s.keys('\uE007');
		await (await row('Right pane', 'qa-dst')).click();
		await s.keys('\uE007');
		await (await row('Left pane', 'local-one.txt')).click();
		await (await s.find('button', 'Copy to the other pane')).click();
		const copied = join(dst, 'local-one.txt');
		const end = Date.now() + 20_000;
		while (!existsSync(copied) && Date.now() < end) await sleep(200);
		assert.equal(readFileSync(copied, 'utf8'), 'copied here\n');
		assert.ok(existsSync(join(src, 'local-one.txt')), 'a copy keeps the source');
		const jobs = await s.invoke('local_jobs');
		assert.equal(jobs[0]?.state, 'done', JSON.stringify(jobs));
	});

	test('the theme and the language switch live', async () => {
		await (await s.find('button', 'Settings')).click();
		await (await s.find('button', 'Appearance')).click();
		await (await s.find('button', 'Dark')).click();
		await s.waitFor('return document.documentElement.dataset.theme === "dark"');
		await (await s.find('button', 'Language')).click();
		await (await s.find('combobox', 'Language')).click();
		await (await s.find('button', 'Русский')).click();
		await s.find('button', 'Настройки');
		assert.equal(await s.invoke('get_setting', { key: 'i18n.language' }), 'ru');
	});
});
