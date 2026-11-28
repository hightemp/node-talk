import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend, makePeer } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import ShareDialog from './ShareDialog.svelte';

async function setup(share: { text: string | null; uris: string[] }, trusted = true) {
	const peers = [
		makePeer({
			id: 'a',
			nickname: 'alice',
			online: true,
			trust: trusted ? 'trusted' : 'unknown'
		}),
		makePeer({
			id: 'b',
			nickname: 'bob',
			online: false,
			trust: trusted ? 'trusted' : 'unknown'
		})
	];
	const backend = createMockBackend({ peers, share });
	const stores = createStores(backend);
	await stores.start();
	await vi.waitFor(() => expect(stores.share.pending).not.toBeNull());
	const onsent = vi.fn<(id: string) => void>();
	await render(ShareDialog, { share: stores.share, peers: stores.peers.sorted, onsent });
	return { backend, stores, onsent };
}

describe('ShareDialog (T-1105)', () => {
	it('sends shared files and text to the picked peer', async () => {
		const { backend, stores, onsent } = await setup({
			text: 'from the trip',
			uris: ['content://m/1/photo.jpg']
		});
		await expect.element(page.getByText('photo.jpg')).toBeVisible();
		await expect.element(page.getByLabelText('Message')).toHaveValue('from the trip');
		const send = page.getByRole('button', { name: 'Send', exact: true });
		await expect.element(send).toBeDisabled();
		await expect.element(page.getByText('offline, sent when back')).toBeVisible();
		await page.getByRole('radio', { name: /alice/ }).click();
		await send.click();
		await vi.waitFor(() => expect(onsent).toHaveBeenCalledWith('a'));
		expect(backend.calls.sendText?.[0]).toEqual(['a', 'from the trip', null]);
		expect(stores.share.pending).toBeNull();
	});

	it('says when shared files could not be read', async () => {
		await setup({ text: null, uris: ['content://m/gone/'] });
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent('Could not read 1 shared file');
		await page.getByRole('radio', { name: /alice/ }).click();
		await expect
			.element(page.getByRole('button', { name: 'Send', exact: true }))
			.toBeDisabled();
	});

	it('explains when nobody can receive, and cancels', async () => {
		const { stores } = await setup({ text: 'hi', uris: [] }, false);
		await expect.element(page.getByText('No trusted peers yet')).toBeVisible();
		await page.getByRole('button', { name: 'Cancel' }).click();
		expect(stores.share.pending).toBeNull();
	});
});
