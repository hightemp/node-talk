import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import GlobalSearch from './GlobalSearch.svelte';

describe('GlobalSearch', () => {
	it('finds messages in every chat and opens the chosen one', async () => {
		const backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice' }),
				makePeer({ id: 'b', nickname: 'bob', display_name: 'Bobby' })
			],
			messages: [
				makeMessage({ id: 'm1', peer_id: 'a', ts: 1, body: 'the invoice is attached' }),
				makeMessage({
					id: 'm2',
					peer_id: 'b',
					ts: 2,
					body: 'Invoice paid',
					direction: 'outgoing'
				}),
				makeMessage({ id: 'm3', peer_id: 'b', ts: 3, body: 'unrelated' })
			]
		});
		const stores = createStores(backend);
		await stores.start();
		const onopen = vi.fn();
		await render(GlobalSearch, {
			open: true,
			chats: stores.chats,
			peers: stores.peers,
			onopen,
			delay: 0
		});
		await expect.element(page.getByText('Type to search all chats')).toBeVisible();
		await expect.element(page.getByRole('listbox', { name: 'Results' })).toBeInTheDocument();
		await userEvent.keyboard('invoice');
		const items = page.getByRole('option');
		await expect.element(items.nth(1)).toBeVisible();
		expect(items.elements().length).toBe(2);
		// Newest first, with the peer's shown name and the hit marked.
		const first = items.elements()[0];
		expect(first.textContent).toMatch(/Bobby\s*You/);
		expect(first.querySelector('mark')?.textContent).toBe('Invoice');
		await userEvent.keyboard('{ArrowDown}{Enter}');
		await vi.waitFor(() => expect(onopen).toHaveBeenCalledWith('a', 'm1'));
		stores.stop();
	});

	it('says when nothing matches', async () => {
		const stores = createStores(createMockBackend({}));
		await render(GlobalSearch, {
			open: true,
			chats: stores.chats,
			peers: stores.peers,
			onopen: vi.fn(),
			delay: 0
		});
		await page.getByRole('combobox').fill('nothing');
		await expect.element(page.getByText('No matches')).toBeVisible();
	});
});
