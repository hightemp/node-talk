import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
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
		await page.getByRole('button', { name: /^Alice/ }).click();
		expect(nav.peerId).toBe('alice');
		await page.getByRole('button', { name: 'Transfers' }).click();
		await expect.element(page.getByRole('heading', { name: 'Transfers' })).toBeVisible();
		await page.getByRole('button', { name: 'Event log' }).click();
		await expect.element(page.getByRole('heading', { name: 'Event log' })).toBeVisible();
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
		await expect.element(page.getByRole('button', { name: /^Alice/ })).toBeVisible();
		await expect
			.element(page.getByRole('navigation', { name: 'Main navigation' }))
			.toBeVisible();
		await page.getByRole('button', { name: /^Alice/ }).click();
		expect(page.getByRole('main', { name: 'Chats' }).query()).toBeNull();
		// T-1106: an open chat takes the whole screen, no bottom navigation.
		expect(page.getByRole('navigation', { name: 'Main navigation' }).query()).toBeNull();
		await page.getByRole('button', { name: 'Back' }).click();
		// The full-screen list is the page's main landmark (T-1301).
		await expect.element(page.getByRole('main', { name: 'Chats' })).toBeVisible();
		app.stop();
	});

	it('opens the palette and the shortcuts sheet from the keyboard', async () => {
		await page.viewport(1280, 800);
		nav.go('chats');
		nav.peerId = null;
		await app.start();
		await render(Page);
		await expect.element(page.getByRole('button', { name: /^Alice/ })).toBeVisible();
		await userEvent.keyboard('{Control>}k{/Control}');
		const input = page.getByRole('combobox');
		await expect.element(input).toHaveFocus();
		await userEvent.keyboard('Дмит');
		await userEvent.keyboard('{Enter}');
		await vi.waitFor(() => expect(nav.peerId).toBe('dmitry'));
		await userEvent.keyboard('{Control>}/{/Control}');
		await expect
			.element(page.getByRole('dialog', { name: 'Keyboard shortcuts' }))
			.toBeVisible();
		await userEvent.keyboard('{Escape}');
		await page.getByRole('button', { name: /Search or run a command/ }).click();
		await expect.element(page.getByRole('combobox')).toHaveFocus();
		await userEvent.keyboard('{Escape}');
		await userEvent.keyboard('{Alt>}{ArrowDown}{/Alt}');
		expect(nav.peerId).not.toBe('dmitry');
		app.stop();
	});
});
