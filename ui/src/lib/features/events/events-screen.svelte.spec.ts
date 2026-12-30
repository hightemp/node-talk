import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import { toasts } from '#lib/ui/index.ts';
import EventsScreen from './EventsScreen.svelte';

describe('EventsScreen', () => {
	let backend: MockBackend;
	let stores: Stores;
	const sizing = document.createElement('style');
	sizing.textContent = '.events-screen { block-size: 600px !important; }';
	document.head.append(sizing);

	beforeEach(async () => {
		await page.viewport(1100, 700);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'p1', nickname: 'alice' }),
				makePeer({ id: 'p2', nickname: 'bob' })
			],
			events: [
				{
					id: 3,
					ts: 300,
					level: 'error',
					kind: 'file_failed',
					peer_id: 'p1',
					text: 'disk full'
				},
				{ id: 2, ts: 200, level: 'warn', kind: 'key_changed', peer_id: 'p2', text: null },
				{ id: 1, ts: 100, level: 'info', kind: 'peer_lost', peer_id: 'p1', text: null }
			]
		});
		stores = createStores(backend);
		await stores.start();
	});

	const kinds = () =>
		[...document.querySelectorAll('[data-event] .kind')].map((n) => n.textContent?.trim());

	it('shows events newest first with level, kind, peer and details', async () => {
		await render(EventsScreen, { stores });
		await expect.element(page.getByRole('heading', { name: 'Event log' })).toBeVisible();
		await vi.waitFor(() =>
			expect(kinds()).toEqual([
				'File transfer failed',
				'Peer key changed',
				'Peer went offline'
			])
		);
		await expect.element(page.getByText('3 events')).toBeVisible();
		await expect.element(page.getByText('disk full')).toBeVisible();
		await expect.element(page.getByRole('list', { name: 'Events' })).toBeVisible();
	});

	it('names a removed peer instead of showing its id (T-1615)', async () => {
		backend.emit({ kind: 'peer_removed', peer_id: 'p2' });
		await render(EventsScreen, { stores });
		await expect.element(page.getByText('Removed peer')).toBeVisible();
		expect(page.getByText('p2', { exact: true }).query()).toBeNull();
	});

	it('filters by level in the core and by text locally', async () => {
		await render(EventsScreen, { stores });
		await vi.waitFor(() => expect(kinds()).toHaveLength(3));
		await page.getByRole('radio', { name: 'Errors' }).click();
		await vi.waitFor(() => expect(kinds()).toEqual(['File transfer failed']));
		expect(stores.events.filter.level).toBe('error');
		await page.getByRole('radio', { name: 'All levels' }).click();
		await vi.waitFor(() => expect(kinds()).toHaveLength(3));
		await page.getByRole('searchbox', { name: 'Search events' }).fill('bob');
		await vi.waitFor(() => expect(kinds()).toEqual(['Peer key changed']));
		await page.getByRole('searchbox', { name: 'Search events' }).fill('zzz');
		await expect.element(page.getByText('No events match the filters.')).toBeVisible();
	});

	it('filters by kind and peer', async () => {
		await render(EventsScreen, { stores });
		await vi.waitFor(() => expect(kinds()).toHaveLength(3));
		await page.getByRole('combobox', { name: 'Peer' }).click();
		await page.getByRole('option', { name: 'alice' }).click();
		await vi.waitFor(() =>
			expect(kinds()).toEqual(['File transfer failed', 'Peer went offline'])
		);
		await page.getByRole('combobox', { name: 'Kind' }).click();
		await page.getByRole('option', { name: 'Peer went offline' }).click();
		await vi.waitFor(() => expect(kinds()).toEqual(['Peer went offline']));
	});

	it('exports what the filters match', async () => {
		const pickSavePath = vi.fn((name: string) => Promise.resolve(`/out/${name}`));
		await render(EventsScreen, { stores, pickSavePath });
		await vi.waitFor(() => expect(kinds()).toHaveLength(3));
		await page.getByRole('button', { name: 'Export' }).click();
		await page.getByRole('menuitem', { name: 'Export as JSON' }).click();
		await vi.waitFor(() => expect(backend.calls.exportEvents).toHaveLength(1));
		const [dest, format] = backend.calls.exportEvents[0];
		expect(format).toBe('json');
		expect(dest).toMatch(/^\/out\/nodetalk-events-\d{4}-\d{2}-\d{2}\.json$/);
		await vi.waitFor(() =>
			expect(toasts.items.map((x) => x.message)).toContain('Exported 3 events')
		);
	});

	it('shows an empty state without events', async () => {
		const empty = createStores(createMockBackend({}));
		await empty.start();
		await render(EventsScreen, { stores: empty });
		await expect.element(page.getByText('No events yet')).toBeVisible();
	});
});
