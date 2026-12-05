import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import EmojiPicker from './EmojiPicker.svelte';
import { RECENT_KEY, TONE_KEY, parseEmojiSet } from './emoji.ts';

const TONES = ['👍🏻', '👍🏼', '👍🏽', '👍🏾', '👍🏿'];
const set = parseEmojiSet(
	{
		groups: [
			{ id: 'smileys', items: [['😀'], ['😺']] },
			{ id: 'people', items: [['👍', TONES], ['👀']] },
			{ id: 'animals', items: [['🐱']] },
			{ id: 'food', items: [] },
			{ id: 'travel', items: [] },
			{ id: 'activities', items: [] },
			{ id: 'objects', items: [] },
			{ id: 'symbols', items: [] },
			{ id: 'flags', items: [] }
		]
	},
	[
		'grinning face|happy',
		'grinning cat|face',
		'thumbs up|like yes',
		'eyes|look',
		'cat|pet kitten'
	]
);

async function setup(stored: Record<string, string> = {}, extra: Record<string, unknown> = {}) {
	const saved = { ...stored };
	const prefs = {
		get: vi.fn((k: string) => Promise.resolve(saved[k] ?? null)),
		set: vi.fn((k: string, v: string) => {
			saved[k] = v;
			return Promise.resolve();
		})
	};
	const onpick = vi.fn();
	await render(EmojiPicker, { onpick, prefs, load: () => Promise.resolve(set), ...extra });
	return { onpick, prefs, saved };
}

describe('EmojiPicker (T-1403)', () => {
	it('shows one group per tab and picks from it', async () => {
		const { onpick, saved } = await setup();
		const tabs = page.getByRole('tab');
		await expect.element(tabs.nth(0)).toHaveAccessibleName('Recently used');
		expect(tabs.all()).toHaveLength(10);
		await expect
			.element(page.getByRole('tab', { name: 'Smileys & emotion' }))
			.toHaveAttribute('aria-selected', 'true');
		await expect.element(page.getByRole('button', { name: 'grinning cat' })).toBeVisible();
		expect(page.getByRole('button', { name: 'cat', exact: true }).query()).toBeNull();

		await page.getByRole('tab', { name: 'Animals & nature' }).click();
		await page.getByRole('button', { name: 'cat', exact: true }).click();
		expect(onpick).toHaveBeenCalledWith('🐱');
		await vi.waitFor(() => expect(saved[RECENT_KEY]).toBe('🐱'));

		await page.getByRole('tab', { name: 'Recently used' }).click();
		await expect
			.element(page.getByRole('tabpanel').getByRole('button', { name: 'cat', exact: true }))
			.toBeVisible();
	});

	it('opens on recently used ones when there are some', async () => {
		await setup({ [RECENT_KEY]: '👀 😀' });
		await expect
			.element(page.getByRole('tab', { name: 'Recently used' }))
			.toHaveAttribute('aria-selected', 'true');
		const cells = page.getByRole('tabpanel').getByRole('button');
		await expect.element(cells.nth(0)).toHaveAccessibleName('eyes');
		await expect.element(cells.nth(1)).toHaveAccessibleName('grinning face');
	});

	it('searches all groups by name and keyword; Enter picks the first', async () => {
		const { onpick } = await setup();
		const box = page.getByRole('searchbox', { name: 'Search emoji' });
		await box.fill('kitten');
		const results = page.getByRole('group', { name: 'Search results' });
		await expect
			.element(results.getByRole('button', { name: 'cat', exact: true }))
			.toBeVisible();
		await box.fill('grin');
		await vi.waitFor(() => expect(results.getByRole('button').all()).toHaveLength(2));
		await userEvent.keyboard('{Enter}');
		expect(onpick).toHaveBeenCalledWith('😀');
		await box.fill('zebra');
		await expect.element(page.getByText('No emoji found')).toBeVisible();
	});

	it('remembers the skin tone and applies it', async () => {
		const { onpick, saved } = await setup({ [TONE_KEY]: '2' });
		await page.getByRole('tab', { name: 'People & body' }).click();
		await expect
			.element(page.getByRole('button', { name: 'thumbs up' }))
			.toHaveTextContent('👍🏼');
		await page.getByRole('button', { name: 'Skin tone' }).click();
		await page.getByRole('radio', { name: 'Dark', exact: true }).click();
		expect(saved[TONE_KEY]).toBe('5');
		await page.getByRole('button', { name: 'thumbs up' }).click();
		expect(onpick).toHaveBeenCalledWith('👍🏿');
		// Emoji without tones stay as they are.
		await expect.element(page.getByRole('button', { name: 'eyes' })).toHaveTextContent('👀');
	});

	it('moves through tabs and the grid with the keyboard', async () => {
		await setup();
		await page.getByRole('tab', { name: 'Smileys & emotion' }).click();
		await userEvent.keyboard('{ArrowRight}');
		await expect
			.element(page.getByRole('tab', { name: 'People & body' }))
			.toHaveAttribute('aria-selected', 'true');
		await page.getByRole('button', { name: 'thumbs up' }).click();
		(page.getByRole('button', { name: 'thumbs up' }).element() as HTMLElement).focus();
		await userEvent.keyboard('{ArrowRight}');
		await expect.element(page.getByRole('button', { name: 'eyes' })).toHaveFocus();
	});

	it('marks emoji already chosen', async () => {
		await setup({}, { selected: (e: string) => e === '😺' });
		await expect
			.element(page.getByRole('button', { name: 'grinning cat' }))
			.toHaveAttribute('aria-pressed', 'true');
		await expect
			.element(page.getByRole('button', { name: 'grinning face' }))
			.toHaveAttribute('aria-pressed', 'false');
	});

	it('says so when the data cannot be loaded', async () => {
		await setup({}, { load: () => Promise.reject(new Error('offline')) });
		await expect.element(page.getByText('Could not load emoji.')).toBeVisible();
	});
});
