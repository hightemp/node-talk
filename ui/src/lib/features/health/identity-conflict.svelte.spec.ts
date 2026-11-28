import { describe, expect, it } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import IdentityConflict from './IdentityConflict.svelte';

describe('IdentityConflict (T-1005)', () => {
	it('shows a copy of our identity when reported and can be dismissed', async () => {
		const backend = createMockBackend({});
		const stores = createStores(backend);
		await stores.start();
		await render(IdentityConflict, { health: stores.health });
		expect(page.getByRole('alert').query()).toBeNull();

		backend.emit({ kind: 'identity_conflict', address: '192.168.1.77:45900' });
		const banner = page.getByText(
			'NodeTalk with your identity is running on 192.168.1.77:45900'
		);
		await expect.element(banner).toBeVisible();
		await page.getByRole('button', { name: 'Dismiss' }).click();
		await expect.element(banner).not.toBeInTheDocument();

		// A new address shows up again.
		backend.emit({ kind: 'identity_conflict', address: '192.168.1.78:45821' });
		await expect
			.element(page.getByText('NodeTalk with your identity is running on 192.168.1.78:45821'))
			.toBeVisible();
		stores.stop();
	});

	it('reads conflicts already known from the network status', async () => {
		const backend = createMockBackend({
			network: { identity_conflicts: ['10.0.0.2:45900'] }
		});
		const stores = createStores(backend);
		await stores.start();
		await render(IdentityConflict, { health: stores.health });
		await expect.element(page.getByText(/running on 10\.0\.0\.2:45900/)).toBeVisible();
		stores.stop();
	});
});
