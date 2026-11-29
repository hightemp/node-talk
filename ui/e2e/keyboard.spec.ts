// T-1301: the app is usable without a mouse.
import { expect, test, type Page } from '@playwright/test';
import { open } from './scenes.ts';

/** Presses Tab until `match` is focused (or gives up). */
async function tabTo(page: Page, match: (name: string) => boolean, max = 40): Promise<string> {
	for (let i = 0; i < max; i++) {
		await page.keyboard.press('Tab');
		const name = await page.evaluate(() => {
			const el = document.activeElement as HTMLElement | null;
			return el?.getAttribute('aria-label') ?? el?.textContent?.trim() ?? '';
		});
		if (match(name)) return name;
	}
	throw new Error('focus never reached the target');
}

/** The focused element shows a focus indicator (outline or ring). */
async function focusVisible(page: Page): Promise<boolean> {
	return page.evaluate(() => {
		const el = document.activeElement as HTMLElement;
		const s = getComputedStyle(el);
		return (
			(s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0) ||
			(s.boxShadow !== 'none' && s.boxShadow !== '')
		);
	});
}

test.beforeEach(async ({ page }) => {
	await open(page);
});

test('Tab reaches the palette, the rail and the peer list, with a visible focus', async ({
	page
}) => {
	await tabTo(page, (n) => n.startsWith('Search or run a command'));
	expect(await focusVisible(page)).toBe(true);
	await tabTo(page, (n) => n.startsWith('Chats'));
	expect(await focusVisible(page)).toBe(true);
	await tabTo(page, (n) => n.startsWith('Alice'));
	expect(await focusVisible(page)).toBe(true);
	// One Tab stop per row action: the row, then its menu button.
	await page.keyboard.press('Tab');
	await expect(page.getByRole('button', { name: 'More actions for Alice' })).toBeFocused();
	await page.keyboard.press('Tab');
	await expect(page.getByRole('button', { name: /^bob/ })).toBeFocused();
});

test('a chat opens and a message is sent from the keyboard', async ({ page }) => {
	await tabTo(page, (n) => n.startsWith('Alice'));
	await page.keyboard.press('Enter');
	const composer = page.getByRole('main').getByRole('textbox');
	await expect(composer).toBeVisible();
	await composer.focus();
	await page.keyboard.type('sent with the keyboard');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('main').getByText('sent with the keyboard')).toBeVisible();
	await expect(composer).toHaveValue('');
});

test('Ctrl+K opens the palette, Escape closes it and focus returns', async ({ page }) => {
	await page.getByRole('searchbox', { name: 'Search peers' }).focus();
	await page.keyboard.press('Control+k');
	const dialog = page.getByRole('dialog');
	await expect(dialog).toBeVisible();
	await expect(dialog.locator(':focus')).toHaveCount(1);
	await page.keyboard.press('Escape');
	await expect(dialog).toBeHidden();
	await expect(page.getByRole('searchbox', { name: 'Search peers' })).toBeFocused();
});

test('the palette runs a command from the keyboard', async ({ page }) => {
	await page.keyboard.press('Control+k');
	await page.keyboard.type('settings');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('dialog')).toBeHidden();
	await expect(
		page.getByRole('navigation').getByRole('button', { name: 'Settings', exact: true })
	).toHaveAttribute('aria-current', 'page');
});

test('dialogs trap focus and give it back on close', async ({ page }) => {
	const add = page.getByRole('button', { name: 'Add by IP address' });
	await add.focus();
	await page.keyboard.press('Enter');
	const dialog = page.getByRole('dialog');
	await expect(dialog).toBeVisible();
	// A form dialog starts in its first field, not on the close button.
	await expect(dialog.getByRole('textbox', { name: 'Address' })).toBeFocused();
	for (let i = 0; i < 12; i++) {
		await page.keyboard.press('Tab');
		await expect(dialog.locator(':focus')).toHaveCount(1);
	}
	await page.keyboard.press('Escape');
	await expect(dialog).toBeHidden();
	await expect(add).toBeFocused();
});

test('menus open from the keyboard and move with the arrows', async ({ page }) => {
	const more = page.getByRole('button', { name: 'More actions for Alice' });
	await more.focus();
	await page.keyboard.press('Enter');
	const menu = page.getByRole('menu');
	await expect(menu).toBeVisible();
	await page.keyboard.press('ArrowDown');
	await expect(menu.getByRole('menuitem').and(page.locator(':focus'))).toHaveCount(1);
	await page.keyboard.press('Escape');
	await expect(menu).toBeHidden();
	await expect(more).toBeFocused();
});

test('settings sections are reachable from the keyboard', async ({ page }) => {
	await page
		.getByRole('navigation')
		.getByRole('button', { name: 'Settings', exact: true })
		.focus();
	await page.keyboard.press('Enter');
	await tabTo(page, (n) => n === 'Appearance');
	await page.keyboard.press('Enter');
	await expect(page.getByRole('main').getByRole('heading', { name: 'Appearance' })).toBeVisible();
});
