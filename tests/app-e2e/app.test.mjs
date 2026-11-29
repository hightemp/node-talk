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
