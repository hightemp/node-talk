import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend, makePeer, makeTransfer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import TransfersScreen from './TransfersScreen.svelte';

describe('TransfersScreen', () => {
	let backend: MockBackend;
	let stores: Stores;

	beforeEach(async () => {
		await page.viewport(1100, 800);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'p1', nickname: 'alice' }),
				makePeer({ id: 'p2', nickname: 'bob' })
			],
			transfers: [
				makeTransfer({
					id: 'a',
					peer_id: 'p1',
					state: 'active',
					file_name: 'report.pdf',
					file_size: 1000,
					bytes_done: 250,
					started_at: 50
				}),
				makeTransfer({
					id: 'b',
					peer_id: 'p2',
					direction: 'outgoing',
					state: 'paused',
					file_name: 'movie.mkv',
					started_at: 40
				}),
				makeTransfer({
					id: 'c',
					peer_id: 'p2',
					direction: 'outgoing',
					state: 'done',
					file_name: 'notes.txt',
					started_at: 30
				}),
				makeTransfer({
					id: 'd',
					peer_id: 'p1',
					state: 'failed',
					file_name: 'big.iso',
					started_at: 20
				})
			]
		});
		stores = createStores(backend);
		await stores.start();
	});

	const screen = (props: Record<string, unknown> = {}) =>
		render(TransfersScreen, { stores, onopenchat: vi.fn(), ...props });

	const names = () =>
		[...document.querySelectorAll('[data-transfer] .name')].map((n) => n.textContent?.trim());

	it('lists recent transfers newest first with peer, state and progress', async () => {
		await screen();
		await expect.element(page.getByRole('heading', { name: 'Transfers' })).toBeVisible();
		await vi.waitFor(() =>
			expect(names()).toEqual(['report.pdf', 'movie.mkv', 'notes.txt', 'big.iso'])
		);
		await expect.element(page.getByText('2 active')).toBeVisible();
		await expect
			.element(page.getByRole('progressbar', { name: 'Transfer of report.pdf' }))
			.toHaveAttribute('aria-valuenow', '25');
		await expect.element(page.getByText('From alice').first()).toBeVisible();
		await expect.element(page.getByText('To bob').first()).toBeVisible();
	});

	it('filters by state, direction and text', async () => {
		await screen();
		await vi.waitFor(() => expect(names()).toHaveLength(4));
		await page.getByRole('radio', { name: 'Failed' }).click();
		expect(names()).toEqual(['big.iso']);
		await page.getByRole('radio', { name: 'All', exact: true }).click();
		await page.getByRole('radio', { name: 'Outgoing' }).click();
		expect(names()).toEqual(['movie.mkv', 'notes.txt']);
		await page.getByRole('searchbox', { name: 'Search transfers' }).fill('notes');
		await vi.waitFor(() => expect(names()).toEqual(['notes.txt']));
	});

	it('runs bulk actions on the selection and clears finished ones', async () => {
		const onopenchat = vi.fn();
		await screen({ onopenchat });
		await vi.waitFor(() => expect(names()).toHaveLength(4));
		await page.getByRole('checkbox', { name: 'Select report.pdf' }).click();
		await page.getByRole('checkbox', { name: 'Select movie.mkv' }).click();
		await expect.element(page.getByText('2 selected')).toBeVisible();
		const bulk = page.getByRole('toolbar', { name: 'Selected transfers' });
		await bulk.getByRole('button', { name: 'Pause' }).click();
		await vi.waitFor(() => expect(backend.calls.pauseTransfer).toEqual([['a']]));
		expect(page.getByText('2 selected').query()).toBeNull();

		await page.getByRole('checkbox', { name: 'Select all' }).click();
		await expect.element(page.getByText('4 selected')).toBeVisible();
		await bulk.getByRole('button', { name: 'Clear from list' }).click();
		await vi.waitFor(() => expect(names()).toEqual(['report.pdf', 'movie.mkv']));
		expect(backend.calls.clearTransfers).toEqual([[['c', 'd']]]);

		await page.getByRole('button', { name: 'Open chat with alice' }).click();
		expect(onopenchat).toHaveBeenCalledWith('p1');
	});

	it('clears all finished transfers in one go and shows an empty state', async () => {
		await screen();
		await vi.waitFor(() => expect(names()).toHaveLength(4));
		await page.getByRole('button', { name: 'Clear finished' }).click();
		await vi.waitFor(() => expect(names()).toEqual(['report.pdf', 'movie.mkv']));
		await page.getByRole('button', { name: 'Cancel transfer' }).first().click();
		await page.getByRole('button', { name: 'Cancel transfer' }).first().click();
		await page.getByRole('button', { name: 'Clear finished' }).click();
		await expect.element(page.getByText('No transfers yet')).toBeVisible();
	});

	it('warns when the downloads folder is not writable (T-814)', async () => {
		expect(document.querySelector('[role="alert"]')).toBeNull();
		const blocked = createMockBackend({
			network: { downloads_dir: '/mnt/gone', downloads_writable: false }
		});
		const st = createStores(blocked);
		await st.start();
		const onsettings = vi.fn();
		await render(TransfersScreen, { stores: st, onopenchat: vi.fn(), onsettings });
		const banner = page.getByRole('alert');
		await expect.element(banner.getByText(/cannot write to \/mnt\/gone/)).toBeVisible();
		await banner.getByRole('button', { name: 'Change downloads folder' }).click();
		expect(onsettings).toHaveBeenCalledWith('files');
		st.stop();
	});
});

describe('TransfersScreen: copies on this device (T-1510)', () => {
	it('shows them with progress, errors and cancel', async () => {
		await page.viewport(1100, 800);
		const job = (over: Record<string, unknown>) => ({
			id: 'j',
			name: 'Photos',
			from: '/home/me/Photos',
			to: '/mnt/usb/Photos',
			remove_source: false,
			state: 'running' as const,
			bytes_done: 250,
			bytes_total: 1000,
			files_done: 1,
			files_total: 4,
			error: null,
			started_at: 50,
			finished_at: null,
			...over
		});
		const backend = createMockBackend({
			localJobs: [
				job({}),
				job({
					id: 'k',
					name: 'notes.txt',
					remove_source: true,
					state: 'failed',
					error: 'disk full',
					files_total: 1,
					started_at: 40
				})
			]
		});
		const stores = createStores(backend);
		await stores.start();
		await render(TransfersScreen, { stores, onopenchat: vi.fn() });
		const local = page.getByRole('region', { name: 'On this device' });
		await expect.element(local.getByText('Copy to /mnt/usb')).toBeVisible();
		await expect.element(local.getByText('Move to /mnt/usb')).toBeVisible();
		await expect.element(local.getByText('1 of 4 files')).toBeVisible();
		await expect.element(local.getByText('disk full')).toBeVisible();
		await expect
			.element(local.getByRole('progressbar', { name: 'Copying Photos' }))
			.toHaveAttribute('aria-valuenow', '25');
		await local.getByRole('button', { name: 'Cancel copying Photos' }).click();
		expect(backend.calls.cancelLocalJob).toEqual([['j']]);
		expect(local.getByRole('button', { name: 'Cancel copying notes.txt' }).query()).toBeNull();
		// No peer transfers: the empty state stays away while jobs show.
		expect(page.getByText('No transfers yet').query()).toBeNull();
	});
});
