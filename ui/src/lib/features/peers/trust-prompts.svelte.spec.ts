import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { createMockBackend, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import TrustPrompts from './TrustPrompts.svelte';

const newcomer = makePeer({
	id: 'n',
	nickname: 'nina',
	trust: 'unknown',
	online: true,
	last_ip: '10.0.0.7',
	last_port: 40000,
	pubkey: 'pk-n'
});
const legacy = makePeer({ id: 'v', nickname: 'vova', trust: 'unknown', fingerprint: 'ab:cd:ef' });

describe('TrustPrompts', () => {
	let backend: MockBackend;
	let stores: Stores;

	beforeEach(async () => {
		backend = createMockBackend({ peers: [newcomer, legacy] });
		stores = createStores(backend);
		await stores.start();
	});
	afterEach(() => stores.stop());

	it('renders nothing without requests', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		expect(page.getByRole('region').query()).toBeNull();
	});

	it('shows nick, address and safety code for a new peer and trusts it', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'new' });
		const card = page.getByRole('region', { name: 'Trust requests' });
		await expect.element(card.getByText('nina wants to connect')).toBeVisible();
		await expect.element(card.getByText('10.0.0.7:40000')).toBeVisible();
		await expect.element(card.getByText('11111 22222 33333')).toBeVisible();
		await card.getByRole('button', { name: 'Trust', exact: true }).click();
		expect(backend.calls.setTrust).toEqual([['n', 'trusted']]);
		await expect.element(card).not.toBeInTheDocument();
	});

	it('docks in the page flow on phones instead of floating over it', async () => {
		await render(TrustPrompts, { peers: stores.peers, docked: true });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'new' });
		const region = page.getByRole('region', { name: 'Trust requests' });
		await expect.element(region).toBeVisible();
		expect(getComputedStyle(region.element()).position).toBe('static');
	});

	it('falls back to the v1 fingerprint when there is no key', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		backend.emit({ kind: 'trust_requested', peer: legacy, reason: 'new' });
		await expect.element(page.getByText('Fingerprint (protocol v1)')).toBeVisible();
		await expect.element(page.getByText('ab:cd:ef')).toBeVisible();
	});

	it('rejects without changing trust and blocks on request', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'new' });
		backend.emit({ kind: 'trust_requested', peer: legacy, reason: 'new' });
		await expect.element(page.getByText('vova wants to connect')).toBeVisible();
		const nina = page.getByRole('article', { name: 'nina wants to connect' });
		await nina.getByRole('button', { name: 'Reject' }).click();
		expect(backend.calls.setTrust).toBeUndefined();
		await expect.element(nina).not.toBeInTheDocument();
		const vova = page.getByRole('article', { name: 'vova wants to connect' });
		await vova.getByRole('button', { name: 'Block' }).click();
		expect(backend.calls.setTrust).toEqual([['v', 'blocked']]);
	});

	it('warns loudly when the key changed', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'key_changed' });
		const card = page.getByRole('article', { name: "nina's key has changed" });
		await expect.element(card).toHaveAttribute('data-reason', 'key_changed');
		await expect.element(card.getByText(/impersonating/)).toBeVisible();
		await card.getByRole('button', { name: 'Trust new key' }).click();
		expect(backend.calls.setTrust).toEqual([['n', 'trusted']]);
	});

	it('opens the chat', async () => {
		const onopenchat = vi.fn();
		await render(TrustPrompts, { peers: stores.peers, onopenchat });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'new' });
		await page.getByRole('button', { name: 'Open chat' }).click();
		expect(onopenchat).toHaveBeenCalledWith('n');
	});

	it('has an "upgraded" variant asking to confirm the new key (T-903)', async () => {
		await render(TrustPrompts, { peers: stores.peers });
		backend.emit({ kind: 'trust_requested', peer: newcomer, reason: 'upgraded' });
		const card = page.getByRole('article', { name: 'nina now uses encryption' });
		await expect.element(card.getByText(/Compare the safety code once/)).toBeVisible();
		await card.getByRole('button', { name: 'Trust new key' }).click();
		expect(backend.calls.setTrust).toEqual([['n', 'trusted']]);
	});
});
