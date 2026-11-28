import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { makePeer } from '#lib/ipc/mock.ts';
import ChatHeader from './ChatHeader.svelte';

const props = () => ({
	peer: makePeer({ id: 'a', nickname: 'alice', display_name: 'Alice Wonderland', online: true }),
	typing: false,
	menu: [{ id: 'rename', label: 'Rename', onSelect: vi.fn() }],
	onsearch: vi.fn(),
	oninfo: vi.fn(),
	onfiles: vi.fn()
});

describe('ChatHeader on a phone (T-1106)', () => {
	it('moves search, files and info into the menu when narrow', async () => {
		await page.viewport(360, 700);
		const p = props();
		await render(ChatHeader, p);
		await expect.element(page.getByRole('heading', { name: 'Alice Wonderland' })).toBeVisible();
		expect(page.getByRole('button', { name: 'Search in chat' }).elements()).toHaveLength(0);
		await page.getByRole('button', { name: /More actions/ }).click();
		await page.getByRole('menuitem', { name: 'Search in chat' }).click();
		expect(p.onsearch).toHaveBeenCalledOnce();
	});

	it('keeps the buttons on wide screens', async () => {
		await page.viewport(1000, 700);
		await render(ChatHeader, props());
		await expect.element(page.getByRole('button', { name: 'Search in chat' })).toBeVisible();
	});
});
