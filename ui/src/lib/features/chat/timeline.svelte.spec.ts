import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend, makeMessage, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import Timeline from './Timeline.svelte';

const NOW = Math.floor(Date.now() / 1000);

describe('Timeline', () => {
	let backend: MockBackend;
	let stores: Stores;
	const peer = makePeer({ id: 'a', nickname: 'alice', online: true });

	// The test container has no height of its own; give the timeline one.
	const sizing = document.createElement('style');
	sizing.textContent = '.timeline { block-size: 500px; flex: none !important; }';
	document.head.append(sizing);

	beforeEach(async () => {
		await page.viewport(900, 600);
		backend = createMockBackend({
			peers: [peer],
			messages: [
				...Array.from({ length: 80 }, (_, i) =>
					makeMessage({
						id: `old${i}`,
						peer_id: 'a',
						ts: NOW - 3 * 86400 + i * 60,
						body: `old message ${i}`,
						status: 'read',
						direction: i % 2 ? 'incoming' : 'outgoing'
					})
				),
				makeMessage({
					id: 'link',
					peer_id: 'a',
					ts: NOW - 120,
					direction: 'incoming',
					status: 'delivered',
					body: 'Docs: https://example.com/guide'
				}),
				makeMessage({
					id: 'mine',
					peer_id: 'a',
					ts: NOW - 60,
					body: 'On my way',
					status: 'delivered'
				}),
				makeMessage({
					id: 'q',
					peer_id: 'a',
					ts: NOW - 30,
					body: 'Queued one',
					status: 'queued'
				})
			],
			unread: { a: 1 }
		});
		stores = createStores(backend);
		await stores.start();
		vi.spyOn(document, 'hasFocus').mockReturnValue(true);
	});

	afterEach(() => {
		stores.stop();
		vi.restoreAllMocks();
	});

	const mountTimeline = (props: Record<string, unknown> = {}) =>
		render(Timeline, { peer, chats: stores.chats, ...props });

	it('shows the latest messages at the bottom with day separator, links and status', async () => {
		await mountTimeline();
		await expect.element(page.getByText('Queued one')).toBeVisible();
		await expect.element(page.getByText('Today')).toBeVisible();
		const link = page.getByRole('link', { name: 'https://example.com/guide' });
		await expect.element(link).toHaveAttribute('href', 'https://example.com/guide');
		await expect.element(page.getByRole('img', { name: 'Delivered' })).toBeVisible();
		await expect.element(page.getByRole('img', { name: 'Waiting for the peer' })).toBeVisible();
	});

	it('marks visible incoming messages read when the window has focus', async () => {
		await mountTimeline();
		await vi.waitFor(() => expect(backend.calls.markRead).toEqual([['a', 'link']]));
	});

	it('does not mark anything read without focus', async () => {
		vi.spyOn(document, 'hasFocus').mockReturnValue(false);
		await mountTimeline();
		await expect.element(page.getByText('Queued one')).toBeVisible();
		await new Promise((r) => setTimeout(r, 100));
		expect(backend.calls.markRead).toBeUndefined();
	});

	it('loads older history when scrolled to the top', async () => {
		const { container } = await mountTimeline();
		await expect.element(page.getByText('Queued one')).toBeVisible();
		expect(stores.chats.messages('a')).toHaveLength(50);
		const list = container.querySelector<HTMLElement>('[role="list"]')!;
		list.scrollTop = 0;
		list.dispatchEvent(new Event('scroll'));
		await vi.waitFor(() => expect(stores.chats.messages('a')).toHaveLength(83));
		list.scrollTop = 0;
		list.dispatchEvent(new Event('scroll'));
		await expect.element(page.getByText(/beginning of your conversation/)).toBeVisible();
	});

	it('keeps loading history when a fast scroll reaches the top mid-load (T-1302)', async () => {
		stores.stop();
		backend = createMockBackend({
			peers: [peer],
			messages: Array.from({ length: 160 }, (_, i) =>
				makeMessage({ id: `h${i}`, peer_id: 'a', ts: NOW - 86400 + i * 60, body: `h ${i}` })
			)
		});
		stores = createStores(backend);
		await stores.start();
		const { container } = await mountTimeline();
		await expect.element(page.getByText('h 159')).toBeVisible();
		const list = container.querySelector<HTMLElement>('[role="list"]')!;
		const atTop = () => {
			list.scrollTop = 0;
			list.dispatchEvent(new Event('scroll'));
		};
		// A fling: the new page is in the store and already scrolled past
		// before the load call has returned.
		const real = stores.chats.loadOlder.bind(stores.chats);
		let first = true;
		stores.chats.loadOlder = async (id: string, size?: number) => {
			await real(id, size);
			if (!first) return;
			first = false;
			await new Promise((r) => requestAnimationFrame(r));
			atTop();
			await new Promise((r) => requestAnimationFrame(r));
		};
		atTop();
		// No further scroll events: the dropped request must not stall paging.
		await vi.waitFor(() => expect(stores.chats.messages('a')).toHaveLength(150));
	});

	it('offers a jump to the latest message when scrolled up', async () => {
		const { container } = await mountTimeline();
		await expect.element(page.getByText('Queued one')).toBeVisible();
		expect(page.getByRole('button', { name: /Jump to latest/ }).query()).toBeNull();
		const list = container.querySelector<HTMLElement>('[role="list"]')!;
		list.scrollTop = list.scrollTop - 1500;
		list.dispatchEvent(new Event('scroll'));
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({
				id: 'new',
				peer_id: 'a',
				ts: NOW,
				direction: 'incoming',
				body: 'Fresh'
			})
		});
		const jump = page.getByRole('button', { name: /Jump to latest/ });
		await expect.element(jump).toBeVisible();
		await expect.element(jump).toHaveAccessibleName(/1 new/);
		await jump.click();
		await expect.element(page.getByText('Fresh')).toBeVisible();
	});

	it('has a message menu: reply, copy, info and cancel for queued', async () => {
		const onreply = vi.fn();
		await mountTimeline({ onreply });
		await page.getByText('On my way').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Reply' }).click();
		expect(onreply).toHaveBeenCalledWith(expect.objectContaining({ id: 'mine' }));
		await page.getByText('On my way').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Message info' }).click();
		const dialog = page.getByRole('dialog', { name: 'Message info' });
		await expect.element(dialog).toBeVisible();
		expect(dialog.element().textContent).toContain('mine');
		await page.getByRole('button', { name: 'Close' }).click();
		await page.getByText('Queued one').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Cancel sending' }).click();
		await expect.element(page.getByText('Queued one')).not.toBeInTheDocument();
		expect(backend.calls.cancelQueued).toEqual([['q']]);
	});

	it('renders the list style with author names', async () => {
		await mountTimeline({ messageStyle: 'list', myName: 'me' });
		await expect.element(page.getByText('alice').first()).toBeVisible();
		await expect.element(page.getByText('me', { exact: true }).first()).toBeVisible();
	});

	it('explains an empty chat depending on trust (T-814)', async () => {
		const quiet = makePeer({ id: 'q', nickname: 'quinn' });
		const strange = makePeer({ id: 's', nickname: 'sam', trust: 'unknown' });
		const b = createMockBackend({ peers: [quiet, strange] });
		const st = createStores(b);
		await st.start();
		const first = await render(Timeline, { peer: quiet, chats: st.chats });
		await expect.element(page.getByText('No messages yet')).toBeVisible();
		await expect.element(page.getByText(/Say hello to quinn/)).toBeVisible();
		await first.unmount();
		await render(Timeline, { peer: strange, chats: st.chats });
		await expect.element(page.getByText(/Trust sam first/)).toBeVisible();
		st.stop();
	});
});
