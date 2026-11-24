import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { makeTransfer } from '#lib/ipc/mock.ts';
import type { Transfer } from '#lib/ipc/backend.ts';
import type { FileAction } from './progress.ts';
import FileCard from './FileCard.svelte';

describe('FileCard', () => {
	it('asks to accept an incoming offer', async () => {
		const onaction = vi.fn<(t: Transfer, a: FileAction) => void>();
		const transfer = makeTransfer({
			id: 'x',
			direction: 'incoming',
			state: 'pending',
			file_name: 'report.pdf',
			file_size: 2 * 1024 * 1024,
			caption: 'Q3 numbers'
		});
		await render(FileCard, { transfer, rate: null, onaction });
		const card = page.getByRole('group', { name: 'File report.pdf, 2 MB' });
		await expect.element(card).toBeVisible();
		await expect.element(page.getByText('Waiting for you to accept')).toBeVisible();
		await expect.element(page.getByText('Q3 numbers')).toBeVisible();
		await page.getByRole('button', { name: 'Accept' }).click();
		await page.getByRole('button', { name: 'Save to…' }).click();
		await page.getByRole('button', { name: 'Decline' }).click();
		expect(onaction.mock.calls.map((c) => c[1])).toEqual(['accept', 'accept_to', 'reject']);
		expect(onaction.mock.calls[0][0]).toBe(transfer);
	});

	it('shows progress, speed and time left while running', async () => {
		const onaction = vi.fn<(t: Transfer, a: FileAction) => void>();
		await render(FileCard, {
			transfer: makeTransfer({
				id: 'y',
				state: 'active',
				file_name: 'movie.mkv',
				file_size: 10 * 1024 * 1024,
				bytes_done: 5 * 1024 * 1024
			}),
			rate: 1024 * 1024,
			onaction
		});
		const bar = page.getByRole('progressbar', { name: 'Transfer of movie.mkv' });
		await expect.element(bar).toHaveAttribute('aria-valuenow', '50');
		const meta = page.getByTestId('file-meta').element().textContent ?? '';
		expect(meta).toContain('5 MB of 10 MB');
		expect(meta).toContain('1 MB/s');
		expect(meta).toContain('5 sec left');
		await page.getByRole('button', { name: 'Pause' }).click();
		await page.getByRole('button', { name: 'Cancel transfer' }).click();
		expect(onaction.mock.calls.map((c) => c[1])).toEqual(['pause', 'cancel']);
	});

	it('opens finished files', async () => {
		const onaction = vi.fn<(t: Transfer, a: FileAction) => void>();
		await render(FileCard, {
			transfer: makeTransfer({
				id: 'z',
				direction: 'incoming',
				state: 'done',
				file_name: 'photo.jpg',
				mime: 'image/jpeg',
				file_size: 300,
				bytes_done: 300
			}),
			rate: null,
			onaction
		});
		expect(page.getByRole('progressbar').query()).toBeNull();
		await expect.element(page.getByText('Received')).toBeVisible();
		await page.getByRole('button', { name: 'Open' }).click();
		await page.getByRole('button', { name: 'Show in folder' }).click();
		await page.getByRole('button', { name: 'Save as…' }).click();
		expect(onaction.mock.calls.map((c) => c[1])).toEqual(['open', 'reveal', 'save_as']);
	});
});
