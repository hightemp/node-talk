// A minimal W3C WebDriver client over fetch, enough to drive the app
// through tauri-driver (T-1304). No dependencies.
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Finds a visible control by its accessible-ish name (aria-label, label,
 *  placeholder or text): exact match first, then prefix. */
const FIND = `
const [kind, name] = arguments;
const norm = (s) => (s || '').replace(/\\s+/g, ' ').trim();
const labelledBy = (e) => (e.getAttribute('aria-labelledby') || '').split(' ')
	.map((id) => document.getElementById(id)?.textContent || '').join(' ');
const nameOf = (e) => norm(e.getAttribute('aria-label') || labelledBy(e) ||
	(e.labels && e.labels[0] && e.labels[0].textContent) ||
	e.getAttribute('placeholder') || e.textContent);
const sel = {
	button: 'button, [role=button], [role=tab], [role=radio], [role=menuitem], [role=menuitemradio], [role=option], a',
	textbox: 'input:not([type=checkbox]):not([type=radio]), textarea',
	combobox: '[role=combobox], select',
	text: '*'
}[kind];
const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
const all = [...document.querySelectorAll(sel)].filter(shown);
if (kind === 'text')
	return all.filter((e) => norm(e.textContent).includes(name))
		.sort((a, b) => a.textContent.length - b.textContent.length)[0] || null;
return all.find((e) => nameOf(e) === name) || all.find((e) => nameOf(e).startsWith(name)) || null;`;

export class Element {
	constructor(session, id) {
		this.s = session;
		this.id = id;
	}
	/** Clicks, retrying while the element is still covered or animating in
	 *  (a closing dialog's overlay, a card sliding in). */
	async click() {
		const end = Date.now() + 5_000;
		for (;;) {
			try {
				return await this.s.cmd('POST', `/element/${this.id}/click`, {});
			} catch (e) {
				if (Date.now() > end || !/not interactable|intercepted/.test(String(e))) throw e;
				await sleep(150);
			}
		}
	}
	type(text) {
		return this.s.cmd('POST', `/element/${this.id}/value`, { text });
	}
	clear() {
		return this.s.cmd('POST', `/element/${this.id}/clear`, {});
	}
	text() {
		return this.s.cmd('GET', `/element/${this.id}/text`);
	}
}

export class Session {
	static async start(base, capabilities) {
		// Talking to msedgedriver directly (Windows, verbose driver log):
		// the same mapping tauri-driver does.
		const tauri = capabilities['tauri:options'];
		if (tauri && process.env.E2E_NATIVE === 'edge') {
			capabilities = {
				browserName: 'webview2',
				'ms:edgeOptions': { binary: tauri.application, args: tauri.args ?? [], webviewOptions: {} }
			};
		}
		const res = await fetch(`${base}/session`, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ capabilities: { alwaysMatch: capabilities } })
		});
		const body = await res.json();
		if (!res.ok) throw new Error(`new session: ${JSON.stringify(body)}`);
		const s = new Session();
		s.base = `${base}/session/${body.value.sessionId}`;
		return s;
	}

	async cmd(method, path, body) {
		const res = await fetch(this.base + path, {
			method,
			headers: { 'content-type': 'application/json' },
			body: body === undefined ? undefined : JSON.stringify(body)
		});
		const json = await res.json().catch(() => ({}));
		if (!res.ok) throw new Error(`${method} ${path}: ${JSON.stringify(json.value ?? json)}`);
		return json.value;
	}

	/** Runs `script` (a function body using `arguments`) in the page. */
	async exec(script, ...args) {
		const v = await this.cmd('POST', '/execute/sync', { script, args });
		return v && typeof v === 'object' && ELEMENT in v ? new Element(this, v[ELEMENT]) : v;
	}

	/** Polls `script` until it returns something truthy. */
	async waitFor(script, args = [], { timeout = 15_000, what = script } = {}) {
		const end = Date.now() + timeout;
		let last;
		while (Date.now() < end) {
			try {
				last = await this.exec(script, ...args);
				if (last) return last;
			} catch (e) {
				last = e;
			}
			await sleep(150);
		}
		throw new Error(`timed out waiting for ${what} (last: ${last})`);
	}

	/** A visible control by name: `button`, `textbox`, `combobox`, or any `text`. */
	find(kind, name, opts = {}) {
		return this.waitFor(FIND, [kind, name], { what: `${kind} "${name}"`, ...opts });
	}

	async gone(kind, name, { timeout = 10_000 } = {}) {
		const end = Date.now() + timeout;
		while (Date.now() < end) {
			if (!(await this.exec(FIND, kind, name))) return;
			await sleep(150);
		}
		throw new Error(`${kind} "${name}" is still shown`);
	}

	/** Calls a Tauri command from the page. */
	invoke(command, args = {}) {
		return this.cmd('POST', '/execute/async', {
			script:
				'const [c, a, done] = arguments; window.__TAURI_INTERNALS__.invoke(c, a).then(done, (e) => done({ error: String(e) }));',
			args: [command, args]
		});
	}

	keys(text) {
		return this.cmd('POST', '/actions', {
			actions: [
				{
					type: 'key',
					id: 'kb',
					actions: [...text].flatMap((ch) => [
						{ type: 'keyDown', value: ch },
						{ type: 'keyUp', value: ch }
					])
				}
			]
		});
	}

	screenshot() {
		return this.cmd('GET', '/screenshot');
	}

	close() {
		return this.cmd('DELETE', '');
	}
}
