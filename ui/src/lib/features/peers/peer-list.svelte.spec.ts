import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import PeerList from './PeerList.svelte';
import AddPeerDialog from './AddPeerDialog.svelte';
import { ApiErrorException } from '#lib/ipc/index.ts';

describe('PeerList', () => {
	let backend: MockBackend;
	let stores: Stores;

	beforeEach(async () => {
		await page.viewport(1280, 800);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice', online: true, platform: 'linux' }),
				makePeer({ id: 'b', nickname: 'bob', display_name: 'Robert' }),
				makePeer({ id: 'c', nickname: 'carol', trust: 'blocked' }),
				makePeer({ id: 'd', nickname: 'dave', trust: 'unknown', online: true })
			],
			unread: { b: 4 }
		});
		stores = createStores(backend);
		await stores.start();
	});

	afterEach(() => {
		stores.stop();
	});

	// The row button's name starts with the peer name ("More actions for …" does not).
	const row = (name: RegExp) => page.getByRole('button', { name: new RegExp(`^${name.source}`) });

	it('lists peers with unread badges and opens a chat', async () => {
		const onopen = vi.fn();
		await render(PeerList, { peers: stores.peers, selected: 'a', onopen });
		await expect.element(row(/alice/)).toHaveAttribute('aria-current', 'true');
		await vi.waitFor(() =>
			expect(row(/Robert/).element().textContent).toMatch(/, 4 unread\s*$/)
		);
		expect(row(/dave/).element().textContent).toContain('Wants to connect');
		expect(row(/carol/).query()).toBeNull();
		await row(/Robert/).click();
		expect(onopen).toHaveBeenCalledWith('b');
	});

	it('marks v1 peers as outdated while compatibility is off (T-1003)', async () => {
		await render(PeerList, { peers: stores.peers, selected: null, onopen: vi.fn() });
		backend.emit({ kind: 'peer_updated', peer: { ...stores.peers.get('a')!, outdated: true } });
		await vi.waitFor(() =>
			expect(row(/alice/).element().textContent).toContain('Outdated version')
		);
		expect(row(/Robert/).element().textContent).not.toContain('Outdated version');
	});

	it('searches and filters', async () => {
		await render(PeerList, { peers: stores.peers, selected: null, onopen: vi.fn() });
		await page.getByRole('searchbox', { name: 'Search peers' }).fill('rob');
		await expect.element(row(/Robert/)).toBeVisible();
		expect(row(/alice/).query()).toBeNull();
		await page.getByRole('searchbox', { name: 'Search peers' }).fill('zzz');
		await expect.element(page.getByText('No peers match')).toBeVisible();
		await page.getByRole('searchbox', { name: 'Search peers' }).fill('');
		await page.getByRole('radio', { name: 'Online' }).click();
		await expect.element(row(/alice/)).toBeVisible();
		expect(row(/Robert/).query()).toBeNull();
		await page.getByRole('radio', { name: 'Blocked' }).click();
		await expect.element(row(/carol/)).toBeVisible();
		await page.getByRole('radio', { name: 'Unread' }).click();
		await expect.element(row(/Robert/)).toBeVisible();
	});

	it('pins, renames and removes from the menu', async () => {
		await render(PeerList, { peers: stores.peers, selected: null, onopen: vi.fn() });
		await page.getByRole('button', { name: 'More actions for alice' }).click();
		await page.getByRole('menuitem', { name: 'Pin' }).click();
		await vi.waitFor(() => expect(backend.calls.setPeerFlags).toEqual([['a', true, false]]));

		await page.getByRole('button', { name: 'More actions for Robert' }).click();
		await page.getByRole('menuitem', { name: 'Rename…' }).click();
		const name = page.getByRole('textbox', { name: 'Name' });
		await expect.element(name).toHaveValue('Robert');
		await name.fill('Bobby');
		await userEvent.keyboard('{Enter}');
		await vi.waitFor(() => expect(backend.calls.renamePeer).toEqual([['b', 'Bobby']]));

		await page.getByRole('button', { name: /More actions for Bobby/ }).click();
		await page.getByRole('menuitem', { name: 'Remove…' }).click();
		await expect.element(page.getByRole('dialog', { name: 'Remove Bobby?' })).toBeVisible();
		await page.getByRole('button', { name: 'Remove' }).click();
		await vi.waitFor(() => expect(backend.calls.removePeer).toEqual([['b']]));
		await expect.element(row(/Bobby/)).not.toBeInTheDocument();
	});

	it('opens the same menu on right-click', async () => {
		await render(PeerList, { peers: stores.peers, selected: null, onopen: vi.fn() });
		await row(/dave/).click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Trust' }).click();
		await vi.waitFor(() => expect(backend.calls.setTrust).toEqual([['d', 'trusted']]));
	});

	it('shows presence details on the avatar', async () => {
		await render(PeerList, { peers: stores.peers, selected: null, onopen: vi.fn() });
		await page.getByRole('img', { name: 'alice' }).hover();
		await vi.waitFor(() =>
			expect(page.getByRole('tooltip').element().textContent).toMatch(/Online[\s\S]*linux/)
		);
	});

	it('has an empty state with an add action', async () => {
		const empty = createStores(createMockBackend());
		await empty.start();
		const onadd = vi.fn();
		await render(PeerList, { peers: empty.peers, selected: null, onopen: vi.fn(), onadd });
		await expect.element(page.getByText('No peers yet')).toBeVisible();
		await page.getByRole('button', { name: 'Add by IP address' }).first().click();
		expect(onadd).toHaveBeenCalled();
		empty.stop();
	});
});

describe('AddPeerDialog', () => {
	it('validates, connects and reports the new peer', async () => {
		const backend = createMockBackend();
		const stores = createStores(backend);
		await stores.start();
		const onconnected = vi.fn();
		await render(AddPeerDialog, { open: true, peers: stores.peers, onconnected });
		const field = page.getByRole('textbox', { name: 'Address' });
		await field.fill('192.168.1.20');
		await page.getByRole('button', { name: 'Connect' }).click();
		await expect.element(page.getByText(/Add the port/)).toBeVisible();
		expect(backend.calls.connectManual).toBeUndefined();
		await field.fill('192.168.1.20:45823');
		await userEvent.keyboard('{Enter}');
		await vi.waitFor(() => expect(onconnected).toHaveBeenCalled());
		expect(backend.calls.connectManual).toEqual([['192.168.1.20:45823']]);
		await expect.element(field).not.toBeInTheDocument();
		stores.stop();
	});

	it('shows why a connection failed and keeps the dialog open', async () => {
		const backend = createMockBackend();
		backend.connectManual = () =>
			Promise.reject(
				new ApiErrorException({ kind: 'network', message: 'connection refused' })
			);
		const stores = createStores(backend);
		await stores.start();
		await render(AddPeerDialog, { open: true, peers: stores.peers, onconnected: vi.fn() });
		await page.getByRole('textbox', { name: 'Address' }).fill('10.0.0.2:5000');
		await page.getByRole('button', { name: 'Connect' }).click();
		// T-1610: in words of the app, not the OS text.
		await expect
			.element(page.getByText(/Could not reach 10\.0\.0\.2:5000\. Check that NodeTalk runs/))
			.toBeVisible();
		expect(page.getByText(/connection refused/).query()).toBeNull();
		await expect.element(page.getByRole('textbox', { name: 'Address' })).toBeVisible();
		await page.getByRole('textbox', { name: 'Address' }).fill('10.0.0.2:99999');
		await page.getByRole('button', { name: 'Connect' }).click();
		await expect.element(page.getByText('Ports go from 1 to 65535.')).toBeVisible();
		stores.stop();
	});

	it('warns when discovery failed and offers a way out (T-814)', async () => {
		const failing = createMockBackend({
			peers: [makePeer({ id: 'a', nickname: 'alice' })],
			network: { discovery: { state: 'failed', error: 'address in use' } }
		});
		const st = createStores(failing);
		await st.start();
		const onadd = vi.fn();
		const onnetwork = vi.fn();
		await render(PeerList, {
			peers: st.peers,
			selected: null,
			onopen: vi.fn(),
			onadd,
			health: st.health,
			onnetwork
		});
		const banner = page.getByRole('alert');
		await expect.element(banner.getByText(/address in use/)).toBeVisible();
		await banner.getByRole('button', { name: 'Network settings' }).click();
		expect(onnetwork).toHaveBeenCalled();
		st.stop();
	});

	it('shows diagnostics in the empty state (T-814)', async () => {
		const empty = createMockBackend({ network: { addresses: ['10.0.0.9'], tcp_port: 4000 } });
		const st = createStores(empty);
		await st.start();
		await render(PeerList, {
			peers: st.peers,
			selected: null,
			onopen: vi.fn(),
			onadd: vi.fn(),
			health: st.health
		});
		await expect.element(page.getByText('No peers yet')).toBeVisible();
		await expect.element(page.getByText('Working')).toBeVisible();
		await expect.element(page.getByText('10.0.0.9:4000')).toBeVisible();
		await expect
			.element(page.getByRole('button', { name: 'Copy 10.0.0.9:4000' }))
			.toBeVisible();
		expect(page.getByRole('alert').query()).toBeNull();
		st.stop();
	});
});
