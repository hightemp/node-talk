import { describe, expect, it } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import Page from './+page.svelte';
import { app } from '#lib/stores/app.ts';
import { nav } from '#lib/shell/nav.svelte.ts';

describe('app shell', () => {
	it('shows navigation and the peers of the (demo) backend', async () => {
		await page.viewport(1280, 800);
		await app.start();
		await render(Page);
		await expect
			.element(page.getByRole('navigation', { name: 'Main navigation' }))
			.toBeVisible();
		await expect.element(page.getByText('Select a chat')).toBeVisible();
		await page.getByRole('button', { name: /Alice/ }).click();
		expect(nav.peerId).toBe('alice');
		await page.getByRole('button', { name: 'Settings' }).click();
		await expect.element(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
		app.stop();
	});

	it('stacks list and chat on narrow windows', async () => {
		await page.viewport(390, 800);
		nav.go('chats');
		nav.peerId = null;
		await app.start();
		await render(Page);
		await expect.element(page.getByRole('button', { name: /Alice/ })).toBeVisible();
		await page.getByRole('button', { name: /Alice/ }).click();
		expect(page.getByRole('complementary').query()).toBeNull();
		await page.getByRole('button', { name: 'Back' }).click();
		await expect.element(page.getByRole('complementary')).toBeVisible();
		app.stop();
	});
});
