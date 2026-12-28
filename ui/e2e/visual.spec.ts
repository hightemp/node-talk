// T-1303: visual snapshots of the key screens in every built-in palette,
// light and dark, and all three densities. Fonts differ between systems,
// so snapshots are taken in the pinned Playwright container
// (`make test-visual`, CI job "UI visual"); update with `make test-visual-update`.
import { expect, test, type Page } from '@playwright/test';
import { SCENES, open, openChat, type Look } from './scenes.ts';

const PALETTES: Required<Pick<Look, 'mode' | 'palette'>>[] = [
	{ mode: 'light', palette: 'light' },
	{ mode: 'light', palette: 'sepia' },
	{ mode: 'light', palette: 'high-contrast-light' },
	{ mode: 'dark', palette: 'dark' },
	{ mode: 'dark', palette: 'graphite' },
	{ mode: 'dark', palette: 'midnight' },
	{ mode: 'dark', palette: 'high-contrast-dark' }
];
const DENSITIES = ['compact', 'cozy', 'comfortable'] as const;

async function snap(page: Page, name: string) {
	// Web fonts and lazy images settle before the shot.
	await page.evaluate(() => document.fonts.ready);
	await expect(page).toHaveScreenshot(`${name}.png`);
}

test.describe('palettes × densities: chat', () => {
	for (const { mode, palette } of PALETTES) {
		for (const density of DENSITIES) {
			test(`${palette} ${density}`, async ({ page }) => {
				await open(page, { mode, palette, density });
				await openChat(page);
				await snap(page, `chat-${palette}-${density}`);
			});
		}
	}
});

const KEY_SCENES = [
	'chats-empty',
	'peer-menu',
	'palette',
	'add-by-ip',
	'files',
	'files-grid',
	'transfers',
	'events',
	'settings-appearance',
	'settings-network',
	'settings-sharing',
	'sharing-editor',
	'trust-prompt',
	'onboarding',
	'share'
];

test.describe('key screens', () => {
	for (const mode of ['light', 'dark'] as const) {
		for (const scene of SCENES.filter((s) => KEY_SCENES.includes(s.name))) {
			test(`${scene.name} ${mode}`, async ({ page }) => {
				await open(page, { mode }, scene.extra);
				await scene.go?.(page);
				await snap(page, `${scene.name}-${mode}`);
			});
		}
	}
});

test.describe('Russian', () => {
	test('chat and settings', async ({ page }) => {
		await open(page, { language: 'ru' });
		await openChat(page);
		await snap(page, 'ru-chat');
		await page.getByRole('navigation').getByRole('button', { name: 'Настройки' }).click();
		await snap(page, 'ru-settings');
	});
});

test.describe('phone', () => {
	test.use({ viewport: { width: 390, height: 820 }, hasTouch: true, isMobile: true });
	for (const mode of ['light', 'dark'] as const) {
		test(`list and chat ${mode}`, async ({ page }) => {
			await open(page, { mode });
			await snap(page, `phone-list-${mode}`);
			await openChat(page);
			await snap(page, `phone-chat-${mode}`);
		});
	}
	test('files, one pane at a time (T-1507)', async ({ page }) => {
		await open(page);
		await page.getByRole('navigation').getByRole('button', { name: 'Files' }).click();
		await expect(page.getByRole('group', { name: 'Panes' })).toBeVisible();
		await expect(page.getByRole('option', { name: /^Documents\b/ })).toBeVisible();
		await snap(page, 'phone-files');
	});
	test('trust request docked above the chat', async ({ page }) => {
		await open(page, {}, { prompt: '' });
		await openChat(page);
		await expect(page.getByRole('region', { name: 'Trust requests' })).toBeVisible();
		await snap(page, 'phone-chat-trust-prompt');
	});
});
