// Android smoke (T-1108), the UI half: drives the app's WebView over the
// raw DevTools protocol (Node's WebSocket; Playwright's CDP attach needs
// browser-level calls a WebView does not have). scripts/android-smoke.sh
// starts the app, forwards the DevTools socket and runs a nodetalk-cli
// peer (--echo) that connects. This script trusts that peer, says hello
// and waits for the echo. Exits non-zero on failure or page error.
// (The app speaks first: it drops messages from peers it does not trust
// yet, so a peer greeting right after connecting would go unheard.)
//
//   node scripts/android-smoke.mjs <devtools-url> <peer-nick> <hello> [ready-file]
//
// `ready-file` gets the app's TCP port once the UI is up, so the caller
// can forward it and start the peer.

import { writeFileSync } from 'node:fs';

const [base, nick, hello, readyFile] = process.argv.slice(2);
const echo = `echo: ${hello}`;
const errors = [];
const step = (s) => console.log(`smoke: ${s}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function target() {
	let last = 'no page';
	for (let i = 0; i < 60; i++) {
		try {
			const list = await (await fetch(`${base}/json/list`)).json();
			const page = list.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
			if (page) return page.webSocketDebuggerUrl;
		} catch (e) {
			last = String(e.message);
		}
		await sleep(2000);
	}
	throw new Error(`no WebView to attach to (${last})`);
}

const ws = new WebSocket(await target());
await new Promise((ok, fail) => {
	ws.onopen = ok;
	ws.onerror = () => fail(new Error('DevTools socket failed'));
});
let nextId = 1;
const pending = new Map();
ws.onmessage = (m) => {
	const msg = JSON.parse(m.data);
	if (msg.id && pending.has(msg.id)) {
		pending.get(msg.id)(msg);
		pending.delete(msg.id);
	} else if (msg.method === 'Runtime.exceptionThrown') {
		const d = msg.params.exceptionDetails;
		errors.push(`pageerror: ${d.exception?.description ?? d.text}`.slice(0, 400));
	} else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
		const text = msg.params.args.map((a) => a.value ?? a.description ?? '').join(' ');
		errors.push(`console.error: ${text}`.slice(0, 400));
	}
};
const send = (method, params = {}) =>
	new Promise((resolve) => {
		const id = nextId++;
		pending.set(id, resolve);
		ws.send(JSON.stringify({ id, method, params }));
	});

/** Runs `fn(arg)` in the page; returns its (JSON) result. */
async function run(fn, arg) {
	const r = await send('Runtime.evaluate', {
		expression: `(${fn})(${JSON.stringify(arg)})`,
		awaitPromise: true,
		returnByValue: true
	});
	if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.text);
	return r.result?.result?.value;
}

/** Waits until `fn(arg)` returns something truthy in the page. */
async function until(what, fn, arg, timeout = 90_000) {
	const end = Date.now() + timeout;
	while (Date.now() < end) {
		const v = await run(fn, arg).catch(() => null);
		if (v) return v;
		await sleep(500);
	}
	throw new Error(`timed out: ${what}`);
}

// In-page helpers (serialized into each call).
const clickButton = ({ within, text }) => {
	const root = within ? document.querySelector(within) : document;
	const b = root && [...root.querySelectorAll('button')].find((x) => {
		const name = (x.getAttribute('aria-label') ?? x.textContent ?? '').trim();
		return text.startsWith('^') ? name.startsWith(text.slice(1)) : name === text;
	});
	if (!b) return false;
	b.click();
	return true;
};

await send('Runtime.enable');
try {
	step('waiting for the UI');
	await until('the UI', () => !!document.querySelector('.shell, .first-run'));
	if (await run(clickButton, { text: 'Skip setup' })) step('skipped onboarding');
	// The core picks a free port unless one is set: tell the caller which.
	const port = await until('the TCP port', async () => {
		const status = await window.__TAURI_INTERNALS__.invoke('network_status');
		return status?.tcp_port || 0;
	});
	step(`app listens on port ${port}`);
	if (readyFile) writeFileSync(readyFile, String(port));
	// The CLI names itself right after starting, so its first hello may
	// still carry the host name: take the (only) trust request.
	step('waiting for the peer to ask for trust');
	const card = 'article[aria-label$=" wants to connect"]';
	await until('the trust prompt', (sel) => !!document.querySelector(sel), card);
	await run(clickButton, { within: card, text: 'Trust' });
	step('opening the chat');
	await until('the peer row', clickButton, { text: `^${nick}` });
	step('saying hello');
	await until(
		'the composer',
		(t) => {
			const box = document.querySelector('textarea');
			if (!box || box.disabled) return false;
			const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
			set.call(box, t);
			box.dispatchEvent(new Event('input', { bubbles: true }));
			box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
			return true;
		},
		hello
	);
	step('waiting for the echo');
	await until(
		'the echo',
		(t) => [...document.querySelectorAll('[data-msg-id]')].some((m) => m.textContent.includes(t)),
		echo
	);
	step('echo shown in the app');
} catch (e) {
	errors.push(`step failed: ${e.message}`);
}
ws.close();

if (errors.length) {
	console.error(errors.join('\n'));
	process.exit(1);
}
step('UI part passed');
