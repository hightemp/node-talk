import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import Timeline from './Timeline.svelte';

const at = (h: number, m: number) => new Date(2026, 2, 4, h, m).getTime() / 1000;

describe('Timeline copying (T-816)', () => {
	let stores: Stores;
	let written: string[];
	const peer = makePeer({ id: 'a', nickname: 'alice' });
	const sizing = document.createElement('style');
	sizing.textContent = '.timeline { block-size: 500px; flex: none !important; }';
	document.head.append(sizing);

	beforeEach(async () => {
		await page.viewport(900, 600);
		const backend = createMockBackend({
			peers: [peer],
			messages: [
				makeMessage({
					id: 'm1',
					peer_id: 'a',
					ts: at(9, 0),
					direction: 'incoming',
					body: 'Hello **there**'
				}),
				makeMessage({
					id: 'm2',
					peer_id: 'a',
					ts: at(9, 1),
					direction: 'outgoing',
					body: 'see https://example.org/x ok'
				}),
				makeMessage({
					id: 'm3',
					peer_id: 'a',
					ts: at(9, 2),
					direction: 'incoming',
					body: 'third one'
				})
			]
		});
		stores = createStores(backend);
		await stores.start();
		written = [];
		vi.spyOn(navigator.clipboard, 'writeText').mockImplementation((s: string) => {
			written.push(s);
			return Promise.resolve();
		});
	});
	afterEach(() => {
		vi.restoreAllMocks();
		window.getSelection()?.removeAllRanges();
		stores.stop();
	});

	const view = () => render(Timeline, { peer, chats: stores.chats, myName: 'Me' });
	const body = (id: string) => document.querySelector(`[data-msg-id="${id}"] .body`)!;

	/** First non-empty text node of a message body. */
	function textOf(id: string): Text {
		const w = document.createTreeWalker(body(id), NodeFilter.SHOW_TEXT);
		for (let n = w.nextNode(); n; n = w.nextNode()) if (n.textContent?.trim()) return n as Text;
		throw new Error(`no text in ${id}`);
	}
	function select(fromId: string, fromOff: number, toId: string, toOff: number): void {
		const r = document.createRange();
		r.setStart(textOf(fromId), fromOff);
		r.setEnd(textOf(toId), toOff);
		const sel = window.getSelection()!;
		sel.removeAllRanges();
		sel.addRange(r);
	}
	function copyEvent(): DataTransfer {
		const data = new DataTransfer();
		const e = new ClipboardEvent('copy', {
			bubbles: true,
			cancelable: true,
			clipboardData: data
		});
		body('m1').dispatchEvent(e);
		return data;
	}

	it('copies a selection across messages as a transcript', async () => {
		await view();
		await expect.element(page.getByText('third one')).toBeVisible();
		select('m1', 6, 'm3', 5);
		expect(copyEvent().getData('text/plain')).toBe(
			'[09:00] alice: **there**\n[09:01] Me: see https://example.org/x ok\n[09:02] alice: third'
		);
	});

	it('copies a selection inside one message as plain text', async () => {
		await view();
		await expect.element(page.getByText('third one')).toBeVisible();
		select('m3', 0, 'm3', 5);
		expect(copyEvent().getData('text/plain')).toBe('third');
	});

	it('offers copy actions in the message menu', async () => {
		await view();
		await page.getByText(/see https/).click({ button: 'right' });
		await expect
			.element(page.getByRole('menuitem', { name: 'Copy as Markdown' }))
			.toBeVisible();
		await page.getByRole('menuitem', { name: 'Copy link' }).click();
		await vi.waitFor(() => expect(written).toEqual(['https://example.org/x']));
		await page.getByText(/^Hello/).click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Copy text' }).click();
		await vi.waitFor(() => expect(written.at(-1)).toBe('Hello there'));
	});

	it('selects messages with Shift+click and copies them', async () => {
		await view();
		await page.getByText('third one').click({ modifiers: ['Shift'] });
		const bar = page.getByRole('toolbar', { name: 'Selected messages' });
		await expect.element(bar.getByText('1 message selected')).toBeVisible();
		await page.getByText(/^Hello/).click();
		await expect.element(bar.getByText('2 messages selected')).toBeVisible();
		await bar.getByRole('button', { name: 'Copy' }).click();
		await vi.waitFor(() =>
			expect(written).toEqual(['[09:00] alice: Hello there\n[09:02] alice: third one'])
		);
		await userEvent.keyboard('{Escape}');
		await expect.element(bar).not.toBeInTheDocument();
	});

	it('scopes Ctrl/Cmd+A to the loaded messages of the timeline', async () => {
		await view();
		await page.getByText('third one').click();
		await userEvent.keyboard('{Control>}a{/Control}');
		const bar = page.getByRole('toolbar', { name: 'Selected messages' });
		await expect.element(bar.getByText('3 messages selected')).toBeVisible();
		await userEvent.keyboard('{Control>}c{/Control}');
		await vi.waitFor(() => expect(written.at(-1)?.split('\n')).toHaveLength(3));
	});
});
