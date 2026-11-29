// T-1301: axe audit of every screen in light and dark, plus the contrast
// of every built-in palette (WCAG 2.1 AA).
import { expect, test, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { SCENES, open, openChat, type Look } from './scenes.ts';

async function audit(page: Page, { only, skip }: { only?: string[]; skip?: string[] } = {}) {
	let axe = new AxeBuilder({ page }).withTags([
		'wcag2a',
		'wcag2aa',
		'wcag21a',
		'wcag21aa',
		'best-practice'
	]);
	if (only) axe = axe.withRules(only);
	if (skip) axe = axe.disableRules(skip);
	const { violations } = await axe.analyze();
	const report = violations.flatMap((v) =>
		v.nodes.map(
			(n) =>
				`${v.id} (${v.impact}): ${n.target.join(' ')} — ${n.failureSummary?.split('\n').slice(1).join(' ').trim()}`
		)
	);
	expect(report, report.join('\n')).toEqual([]);
}

for (const mode of ['light', 'dark'] as const) {
	for (const scene of SCENES) {
		test(`${scene.name} (${mode})`, async ({ page }) => {
			await open(page, { mode }, scene.extra);
			await scene.go?.(page);
			await audit(page, { skip: scene.popup ? ['region'] : [] });
		});
	}
}

const PALETTES: Look[] = [
	{ mode: 'light', palette: 'sepia' },
	{ mode: 'light', palette: 'high-contrast-light' },
	{ mode: 'dark', palette: 'graphite' },
	{ mode: 'dark', palette: 'midnight' },
	{ mode: 'dark', palette: 'high-contrast-dark' }
];

for (const look of PALETTES) {
	test(`contrast: ${look.palette}`, async ({ page }) => {
		await open(page, look);
		await openChat(page);
		await audit(page, { only: ['color-contrast'] });
		await page
			.getByRole('navigation')
			.getByRole('button', { name: 'Settings', exact: true })
			.click();
		await audit(page, { only: ['color-contrast'] });
	});
}

test.describe('phone width', () => {
	test.use({ viewport: { width: 390, height: 820 }, hasTouch: true, isMobile: true });
	for (const mode of ['light', 'dark'] as const) {
		test(`chat list, chat and settings (${mode})`, async ({ page }) => {
			await open(page, { mode }, { prompt: '' });
			await expect(page.getByRole('region', { name: 'Trust requests' })).toBeVisible();
			await audit(page);
			await openChat(page);
			await audit(page);
			await page.getByRole('button', { name: 'Back' }).click();
			await page.getByRole('navigation').getByRole('button', { name: 'Settings' }).click();
			await audit(page);
		});
	}
});

// Found with the Windows UI Automation tree (what Narrator reads): a
// peer row ran its name and status together ("AliceOnline") and the list
// had no name.
test('peer rows read as name, flags and status', async ({ page }) => {
	await open(page, { mode: 'light' });
	const list = page.getByRole('list', { name: 'Peers' });
	await expect(list).toBeVisible();
	// Each row's first button carries the row's text, as the list item does.
	const first = list.getByRole('listitem').getByRole('button').first();
	await expect(first).toHaveAccessibleName(/^Alice ?, pinned ?, \S/);
	for (const item of await list.getByRole('listitem').all()) {
		await expect(item.getByRole('button').first()).toHaveAccessibleName(/^\S.* ?, \S/);
	}
});
