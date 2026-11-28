import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockImportApi } from './import.ts';
import LegacyImport from './LegacyImport.svelte';

describe('LegacyImport (T-1002)', () => {
	it('imports found data, then importing again adds nothing', async () => {
		const api = createMockImportApi('found');
		const onimported = vi.fn();
		await render(LegacyImport, { api, peerId: 'mine', onimported });
		await expect
			.element(page.getByText(/NodeTalk 0\.1\.x data found \(me@desk: 3 peers/))
			.toBeVisible();
		await expect.element(page.getByText(/nodetalk\.sqlite$/)).toBeVisible();
		await expect
			.element(page.getByText('Do not run NodeTalk 0.1.x on this device'))
			.toBeVisible();
		// The old identity differs: it can be taken over.
		await page.getByRole('checkbox', { name: 'Use the 0.1.x identity' }).click();
		await page.getByRole('button', { name: 'Import', exact: true }).click();
		await vi.waitFor(() => expect(onimported).toHaveBeenCalledTimes(1));
		expect(api.calls).toEqual([[null, true]]);
		await expect
			.element(page.getByText('Restart NodeTalk to switch to the 0.1.x identity.'))
			.toBeVisible();
		await expect
			.element(page.getByRole('checkbox', { name: 'Use the 0.1.x identity' }))
			.not.toBeInTheDocument();

		await page.getByRole('button', { name: 'Import again' }).click();
		await vi.waitFor(() => expect(api.calls).toHaveLength(2));
		expect(api.calls[1]).toEqual([null, false]);
		await expect.element(page.getByText(/^Last import from .+: nothing new\.$/)).toBeVisible();
	});

	it('says when nothing is found and imports a picked file', async () => {
		const api = createMockImportApi('none');
		const pickFile = vi.fn(() => Promise.resolve('/backup/nodetalk.sqlite'));
		await render(LegacyImport, { api, peerId: 'mine', pickFile });
		await expect
			.element(page.getByText('No NodeTalk 0.1.x data was found on this device.'))
			.toBeVisible();
		await expect
			.element(page.getByRole('button', { name: 'Import again' }))
			.not.toBeInTheDocument();
		await page.getByRole('button', { name: 'Choose file…' }).click();
		await vi.waitFor(() => expect(api.calls).toEqual([['/backup/nodetalk.sqlite', false]]));
		await expect.element(page.getByText(/^Last import from NodeTalk 0\.1\.x/)).toBeVisible();
	});

	it('offers no identity switch when it is already the same', async () => {
		const api = createMockImportApi('found');
		await render(LegacyImport, { api, peerId: '11111111-2222-4333-8444-555555555555' });
		await expect
			.element(page.getByRole('button', { name: 'Import', exact: true }))
			.toBeVisible();
		await expect
			.element(page.getByRole('checkbox', { name: 'Use the 0.1.x identity' }))
			.not.toBeInTheDocument();
	});
});
