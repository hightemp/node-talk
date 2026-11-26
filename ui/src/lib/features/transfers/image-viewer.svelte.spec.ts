import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makeTransfer } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import ImageViewer from './ImageViewer.svelte';
import FileCard from './FileCard.svelte';

// 1×1 pixels: red (thumbnail) and blue (full picture).
const RED =
	'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==';
const BLUE =
	'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPj/HwADAgH/eL9GtQAAAABJRU5ErkJggg==';

const done = makeTransfer({
	id: 'p1',
	peer_id: 'a',
	file_name: 'cat.jpg',
	state: 'done',
	has_thumb: true,
	width: 640,
	height: 480,
	started_at: 1
});
const pending = makeTransfer({
	id: 'p2',
	peer_id: 'a',
	file_name: 'dog.jpg',
	state: 'pending',
	has_thumb: true,
	started_at: 2
});

function setup() {
	const backend = createMockBackend({
		transfers: [done, pending],
		thumbs: { p1: RED, p2: RED },
		images: { p1: BLUE }
	});
	return { backend, stores: createStores(backend) };
}

describe('FileCard thumbnails (T-909)', () => {
	it('shows the thumbnail and opens the viewer', async () => {
		const { stores } = setup();
		const onview = vi.fn();
		await render(FileCard, {
			transfer: done,
			rate: null,
			onaction: vi.fn(),
			loadThumb: (id: string) => stores.transfers.thumb(id),
			onview
		});
		const preview = page.getByRole('button', { name: 'View cat.jpg' });
		await expect.element(preview).toBeVisible();
		expect(preview.element().querySelector('img')?.getAttribute('src')).toBe(RED);
		await preview.click();
		expect(onview).toHaveBeenCalledWith(done);
	});
});

describe('ImageViewer (T-909)', () => {
	it('shows the full picture, pages, zooms and closes', async () => {
		const { backend, stores } = setup();
		const onclose = vi.fn();
		await render(ImageViewer, {
			items: [done, pending],
			start: 0,
			transfers: stores.transfers,
			onclose
		});
		const dialog = page.getByRole('dialog', { name: 'Image viewer' });
		await expect.element(dialog.getByText('1 of 2')).toBeVisible();
		await vi.waitFor(() =>
			expect(dialog.getByRole('img', { name: 'cat.jpg' }).element().getAttribute('src')).toBe(
				BLUE
			)
		);
		expect(backend.calls.transferImage).toEqual([['p1']]);

		await userEvent.keyboard('+');
		await expect
			.element(dialog.getByRole('button', { name: 'Reset zoom' }))
			.toHaveTextContent('125%');
		await userEvent.keyboard('0');
		await expect
			.element(dialog.getByRole('button', { name: 'Reset zoom' }))
			.toHaveTextContent('100%');

		await userEvent.keyboard('{ArrowRight}');
		await expect.element(dialog.getByText('2 of 2')).toBeVisible();
		// Not accepted yet: the thumbnail only, with a note.
		await expect.element(dialog.getByText(/Preview — accept the file/)).toBeVisible();
		expect(dialog.getByRole('img', { name: 'dog.jpg' }).element().getAttribute('src')).toBe(
			RED
		);
		expect(backend.calls.transferImage).toEqual([['p1']]);
		await expect.element(dialog.getByRole('button', { name: 'Next picture' })).toBeDisabled();

		await userEvent.keyboard('{Escape}');
		expect(onclose).toHaveBeenCalled();
	});
});
