import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makePeer, makeTransfer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import type { PeerActions } from './peers.ts';
import PeerPanel from './PeerPanel.svelte';

const NOW = 1_800_000_000;

describe('PeerPanel', () => {
	let backend: MockBackend;
	let stores: Stores;
	let actions: { [K in keyof PeerActions]: ReturnType<typeof vi.fn<PeerActions[K]>> };
	const peer = makePeer({
		id: 'a',
		nickname: 'alice@laptop',
		display_name: 'Alice',
		pubkey: 'k',
		proto_max: 2,
		platform: 'linux',
		app_version: '1.0.0',
		last_ip: '10.0.0.2',
		last_port: 4000,
		online: true
	});

	beforeEach(async () => {
		backend = createMockBackend({
			peers: [peer],
			transfers: [
				makeTransfer({
					id: 'x1',
					peer_id: 'a',
					file_name: 'cat.png',
					state: 'done',
					message_id: 'm1',
					started_at: 2
				}),
				makeTransfer({
					id: 'x2',
					peer_id: 'a',
					file_name: 'plan.pdf',
					state: 'done',
					started_at: 1
				})
			]
		});
		stores = createStores(backend);
		await stores.start();
		actions = {
			rename: vi.fn<PeerActions['rename']>(),
			setPinned: vi.fn<PeerActions['setPinned']>(),
			setMuted: vi.fn<PeerActions['setMuted']>(),
			copySafetyCode: vi.fn<PeerActions['copySafetyCode']>(),
			setTrust: vi.fn<PeerActions['setTrust']>(),
			remove: vi.fn<PeerActions['remove']>()
		};
	});
	afterEach(() => stores.stop());

	const view = (props: Record<string, unknown> = {}) =>
		render(PeerPanel, {
			peer: stores.peers.get('a')!,
			stores,
			actions,
			onclose: vi.fn(),
			now: NOW,
			...props
		});

	it('shows identity, safety code and connection details', async () => {
		await view();
		const panel = page.getByRole('complementary', { name: 'Peer info' });
		await expect.element(panel.getByRole('heading', { name: 'Alice' })).toBeVisible();
		await expect.element(panel.getByText('alice@laptop')).toBeVisible();
		await expect.element(panel.getByText('Trusted')).toBeVisible();
		await expect.element(panel.getByText('11111 22222 33333')).toBeVisible();
		await expect.element(panel.getByText('10.0.0.2:4000')).toBeVisible();
		await expect.element(panel.getByText('Protocol v2, encrypted')).toBeVisible();
		await expect.element(panel.getByText('Linux')).toBeVisible();
	});

	it('takes focus and closes on Escape', async () => {
		const onclose = vi.fn();
		await view({ onclose });
		await expect.element(page.getByRole('button', { name: 'Close peer info' })).toHaveFocus();
		await userEvent.keyboard('{Escape}');
		expect(onclose).toHaveBeenCalled();
	});

	it('runs actions', async () => {
		const onclose = vi.fn();
		await view({ onclose });
		await page.getByRole('switch', { name: 'Pin' }).click();
		expect(actions.setPinned).toHaveBeenCalledWith(expect.objectContaining({ id: 'a' }), true);
		await page.getByRole('button', { name: 'Revoke trust' }).click();
		expect(actions.setTrust).toHaveBeenCalledWith(
			expect.objectContaining({ id: 'a' }),
			'unknown'
		);
		await page.getByRole('button', { name: 'Block' }).click();
		expect(actions.setTrust).toHaveBeenLastCalledWith(
			expect.objectContaining({ id: 'a' }),
			'blocked'
		);
		await page.getByRole('button', { name: 'Remove peer…' }).click();
		expect(actions.remove).toHaveBeenCalled();
		await page.getByRole('button', { name: 'Close peer info' }).click();
		expect(onclose).toHaveBeenCalled();
	});

	it('lists shared images and files with actions', async () => {
		const onfile = vi.fn(() => Promise.resolve());
		const onshowmessage = vi.fn();
		await view({ tab: 'files', onfile, onshowmessage });
		await expect.element(page.getByRole('heading', { name: 'Images' })).toBeVisible();
		await expect.element(page.getByText('cat.png')).toBeVisible();
		await expect.element(page.getByText('plan.pdf')).toBeVisible();
		await page.getByRole('button', { name: 'Show in chat: cat.png' }).click();
		expect(onshowmessage).toHaveBeenCalledWith('m1');
		await page.getByRole('button', { name: /Open: plan\.pdf/ }).click();
		expect(onfile).toHaveBeenCalledWith(expect.objectContaining({ id: 'x2' }), 'open');
	});

	it('falls back to the fingerprint for v1 peers and says when nothing was shared', async () => {
		const legacy = makePeer({
			id: 'v',
			nickname: 'vova',
			fingerprint: 'ab:cd',
			trust: 'unknown'
		});
		const b = createMockBackend({ peers: [legacy] });
		const st = createStores(b);
		await st.start();
		await render(PeerPanel, {
			peer: legacy,
			stores: st,
			actions,
			onclose: vi.fn(),
			tab: 'files'
		});
		await expect.element(page.getByText('No files exchanged with vova yet.')).toBeVisible();
		await page.getByRole('tab', { name: 'Info' }).click();
		await expect.element(page.getByText('Fingerprint (protocol v1)')).toBeVisible();
		await expect.element(page.getByText('ab:cd')).toBeVisible();
		await page.getByRole('button', { name: 'Trust' }).click();
		expect(actions.setTrust).toHaveBeenCalledWith(legacy, 'trusted');
		st.stop();
	});

	it('lets a keyed peer downgrade on request (T-903)', async () => {
		await view();
		await page.getByRole('switch', { name: 'Allow unencrypted connections' }).click();
		expect(backend.calls.setAllowDowngrade).toEqual([['a', true]]);
	});
});
