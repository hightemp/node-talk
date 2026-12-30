import { describe, expect, it } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import type { NetworkStatus } from '#lib/ipc/backend.ts';
import NetworkDiagnostics from './NetworkDiagnostics.svelte';

const status = (o: Partial<NetworkStatus> = {}): NetworkStatus => ({
	discovery: { state: 'active' },
	tcp_port: 45823,
	addresses: ['192.168.1.5'],
	other_addresses: [],
	downloads_dir: '/dl',
	downloads_writable: true,
	identity_conflicts: [],
	local_network: null,
	...o
});

describe('NetworkDiagnostics', () => {
	it('warns when the phone is not on Wi-Fi (T-1102)', async () => {
		await render(NetworkDiagnostics, { status: status({ local_network: false }) });
		await expect
			.element(page.getByText('Not on Wi-Fi: devices on your network cannot see you'))
			.toBeVisible();
	});

	it('lists an address seen on two interfaces once', async () => {
		await render(NetworkDiagnostics, {
			status: status({ addresses: ['192.168.1.5', '10.0.0.2', '192.168.1.5'] })
		});
		await expect.element(page.getByText('10.0.0.2:45823')).toBeVisible();
		expect(page.getByText('192.168.1.5:45823').elements()).toHaveLength(1);
	});

	it('keeps virtual bridges behind "more" (T-1609)', async () => {
		await render(NetworkDiagnostics, {
			status: status({ other_addresses: ['172.17.0.1', '192.168.122.1'] })
		});
		await expect.element(page.getByText('192.168.1.5:45823')).toBeVisible();
		expect(page.getByText('172.17.0.1:45823').query()).toBeNull();
		await page.getByRole('button', { name: '2 more (virtual adapters)' }).click();
		await expect.element(page.getByText('172.17.0.1:45823')).toBeVisible();
		await expect.element(page.getByText('192.168.122.1:45823')).toBeVisible();
	});

	it('says nothing about Wi-Fi where it is unknown or fine', async () => {
		await render(NetworkDiagnostics, { status: status({ local_network: true }) });
		await expect.element(page.getByText('192.168.1.5:45823')).toBeVisible();
		expect(page.getByText(/Not on Wi-Fi/).query()).toBeNull();
	});

	it('fits a narrow panel with many addresses (T-1305)', async () => {
		const host = document.createElement('div');
		host.style.inlineSize = '230px';
		document.body.append(host);
		const many = Array.from({ length: 12 }, (_, i) => `192.168.${100 + i}.1`);
		const { container } = await render(NetworkDiagnostics, {
			target: host,
			props: { status: status({ addresses: many, tcp_port: 38985 }) }
		});
		await expect.element(page.getByText('192.168.111.1:38985')).toBeVisible();
		const panel = container.querySelector('.diag') as HTMLElement;
		expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
		host.remove();
	});
});
