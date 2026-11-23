import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makeMessage, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import ChatView from './ChatView.svelte';

const NOW = Math.floor(Date.now() / 1000);

describe('ChatView', () => {
	let backend: MockBackend;
	let stores: Stores;
	const sizing = document.createElement('style');
	sizing.textContent = '.chat { block-size: 600px !important; }';
	document.head.append(sizing);

	beforeEach(async () => {
		await page.viewport(900, 700);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice', online: true, connected: true }),
				makePeer({ id: 'o', nickname: 'olga', online: false, connected: false }),
				makePeer({ id: 'u', nickname: 'ursula', trust: 'unknown', online: true })
			],
			messages: [
				makeMessage({
					id: 'm1',
					peer_id: 'a',
					ts: NOW - 60,
					direction: 'incoming',
					body: 'Lunch at 1?'
				})
			],
			drafts: [{ peer_id: 'o', body: 'saved draft', reply_to: null, updated_at: 0 }]
		});
		stores = createStores(backend);
		await stores.start();
	});

	afterEach(() => stores.stop());

	const view = (id: string, props: Record<string, unknown> = {}) =>
		render(ChatView, { peer: stores.peers.get(id)!, stores, ...props });

	it('sends with Enter, adds a line with Shift+Enter and clears the draft', async () => {
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.click();
		await userEvent.keyboard('Hello{Shift>}{Enter}{/Shift}there{Enter}');
		await expect.element(page.getByText(/Hello\s+there/)).toBeVisible();
		await expect.element(box).toHaveValue('');
		expect(backend.calls.setTyping?.[0]).toEqual(['a', true]);
		expect(backend.calls.saveDraft?.at(-1)).toEqual(['a', '', null]);
	});

	it('replies with a quote for v1 peers', async () => {
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Reply' }).click();
		await expect.element(page.getByText('Replying to alice')).toBeVisible();
		await page.getByRole('textbox', { name: 'Message to alice' }).fill('Sure');
		await page.getByRole('button', { name: 'Send' }).click();
		await vi.waitFor(() =>
			expect(stores.chats.messages('a').at(-1)?.body).toBe('> alice: Lunch at 1?\nSure')
		);
		expect(page.getByText('Replying to alice').query()).toBeNull();
	});

	it('restores the draft and hints at the offline queue', async () => {
		await view('o');
		await expect
			.element(page.getByRole('textbox', { name: 'Message to olga' }))
			.toHaveValue('saved draft');
		await expect.element(page.getByText(/olga is offline/)).toBeVisible();
		await expect.element(page.getByText('Last seen', { exact: false })).toBeVisible();
	});

	it('locks the composer until the peer is trusted', async () => {
		await view('u');
		expect(page.getByRole('textbox').query()).toBeNull();
		await page.getByRole('button', { name: 'Trust' }).click();
		await vi.waitFor(() => expect(backend.calls.setTrust).toEqual([['u', 'trusted']]));
	});

	it('inserts emoji and attaches files', async () => {
		const pickFiles = vi.fn(() => Promise.resolve(['/tmp/a.txt', '/tmp/b.png']));
		await view('a', { pickFiles });
		await page.getByRole('button', { name: 'Emoji' }).click();
		await page.getByRole('button', { name: '👍' }).click();
		await expect
			.element(page.getByRole('textbox', { name: 'Message to alice' }))
			.toHaveValue('👍');
		await page.getByRole('button', { name: 'Attach files' }).click();
		await vi.waitFor(() => expect(stores.transfers.list).toHaveLength(2));
	});

	it('shows the header with presence, encryption and typing', async () => {
		await view('a');
		await expect.element(page.getByRole('heading', { name: 'alice' })).toBeVisible();
		await expect.element(page.getByRole('img', { name: 'Open connection' })).toBeVisible();
		backend.emit({ kind: 'typing', peer_id: 'a', active: true });
		await expect.element(page.getByText('typing…')).toBeVisible();
	});

	it('blocks sending over the length limit', async () => {
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.fill('x'.repeat(16_001));
		await expect.element(page.getByText('1 character over the limit')).toBeVisible();
		await expect.element(page.getByRole('button', { name: 'Send' })).toBeDisabled();
	});
});
