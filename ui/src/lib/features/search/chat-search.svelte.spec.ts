import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import ChatSearch from './ChatSearch.svelte';

function setup() {
	const backend = createMockBackend({
		peers: [makePeer({ id: 'a', nickname: 'alice' }), makePeer({ id: 'b', nickname: 'bob' })],
		messages: [
			makeMessage({ id: 'old', peer_id: 'a', ts: 1, body: 'lunch at noon?' }),
			makeMessage({ id: 'mid', peer_id: 'a', ts: 2, body: 'no' }),
			makeMessage({ id: 'new', peer_id: 'a', ts: 3, body: 'Lunch is ready' }),
			makeMessage({ id: 'other', peer_id: 'b', ts: 4, body: 'lunch elsewhere' })
		]
	});
	const stores = createStores(backend);
	const onresult = vi.fn();
	const onclose = vi.fn();
	return { stores, onresult, onclose };
}

const lastHit = (fn: ReturnType<typeof vi.fn>) =>
	(fn.mock.calls.at(-1) as [{ id: string } | null, string[]])[0]?.id ?? null;

describe('ChatSearch', () => {
	it('searches this chat, newest first, and steps through hits', async () => {
		const { stores, onresult, onclose } = setup();
		await render(ChatSearch, { chats: stores.chats, peerId: 'a', onresult, onclose, delay: 0 });
		const input = page.getByRole('searchbox', { name: 'Search in chat' });
		await expect.element(input).toHaveFocus();
		await userEvent.keyboard('lunch');
		await expect.element(page.getByText('1 of 2')).toBeVisible();
		expect(lastHit(onresult)).toBe('new');
		expect(onresult.mock.calls.at(-1)![1]).toEqual(['lunch']);
		await userEvent.keyboard('{Enter}');
		await expect.element(page.getByText('2 of 2')).toBeVisible();
		expect(lastHit(onresult)).toBe('old');
		await userEvent.keyboard('{Shift>}{Enter}{/Shift}');
		expect(lastHit(onresult)).toBe('new');
		await page.getByRole('button', { name: 'Previous (older) match' }).click();
		expect(lastHit(onresult)).toBe('old');
		await page.getByRole('button', { name: 'Next (newer) match' }).click();
		expect(lastHit(onresult)).toBe('new');
	});

	it('says when nothing matches and closes on Escape', async () => {
		const { stores, onresult, onclose } = setup();
		await render(ChatSearch, { chats: stores.chats, peerId: 'a', onresult, onclose, delay: 0 });
		await userEvent.keyboard('zebra');
		await expect.element(page.getByText('No matches')).toBeVisible();
		expect(lastHit(onresult)).toBeNull();
		await userEvent.keyboard('{Escape}');
		expect(onclose).toHaveBeenCalled();
	});
});
