import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { i18n } from '#lib/i18n/index.ts';
import { ThemeController } from '#lib/theme/controller.svelte.ts';
import { DEFAULT_THEME } from '#lib/theme/theme.ts';
import { createMockSettingsApi } from '#lib/features/settings/api.ts';
import Onboarding from './Onboarding.svelte';

const makeTheme = () =>
	new ThemeController(
		{ ...DEFAULT_THEME },
		{
			persist: () => Promise.resolve(),
			windowBg: () => Promise.resolve(),
			media: { matches: true, addEventListener() {}, removeEventListener() {} }
		}
	);

describe('Onboarding', () => {
	afterEach(() => i18n.setLocale('en'));

	it('walks through language, name and theme and stores completion', async () => {
		const api = createMockSettingsApi();
		const theme = makeTheme();
		const oncomplete = vi.fn();
		await render(Onboarding, {
			api,
			theme,
			platform: 'linux',
			systemLocale: 'ru-RU',
			oncomplete
		});
		await expect
			.element(page.getByRole('heading', { name: 'Welcome to NodeTalk' }))
			.toBeVisible();
		// English stays preselected; the system language is offered.
		await expect.element(page.getByRole('radio', { name: 'English' })).toBeChecked();
		await expect.element(page.getByText('Your system language is Русский.')).toBeVisible();
		await page.getByRole('button', { name: 'Next' }).click();

		const name = page.getByRole('textbox', { name: 'Display name' });
		await expect.element(name).toHaveValue('me@desk');
		await name.fill(' ');
		await page.getByRole('button', { name: 'Next' }).click();
		await expect.element(page.getByText('The name cannot be empty')).toBeVisible();
		await name.fill('Anna');
		await userEvent.keyboard('{Enter}');

		await expect.element(page.getByRole('heading', { name: 'Pick a look' })).toBeVisible();
		expect(api.calls.setDisplayName).toEqual([['Anna']]);
		await page.getByRole('radio', { name: 'Light', exact: true }).first().click();
		expect(theme.settings.mode).toBe('light');
		await page.getByRole('radio', { name: /Sepia/ }).click();
		expect(theme.settings.paletteLight).toBe('sepia');
		await page.getByRole('button', { name: 'Next' }).click();

		// T-1210: update mode and channel (FR-UP4).
		await expect.element(page.getByRole('heading', { name: 'Updates' })).toBeVisible();
		await page.getByRole('radio', { name: "Don't check (offline networks)" }).click();
		// A pre-release build (1.0.0-dev) starts on beta; the choice is stored.
		await expect.element(page.getByRole('radio', { name: 'Beta' })).toBeChecked();
		await page.getByRole('radio', { name: 'Stable' }).click();
		expect(api.values.get('update.mode')).toBe('off');
		expect(api.values.get('update.channel')).toBe('stable');
		await page.getByRole('button', { name: 'Next' }).click();

		await expect.element(page.getByRole('heading', { name: 'You’re all set' })).toBeVisible();
		await page.getByRole('button', { name: 'Back' }).click();
		await expect.element(page.getByRole('heading', { name: 'Updates' })).toBeVisible();
		await page.getByRole('button', { name: 'Next' }).click();
		await page.getByRole('button', { name: 'Start' }).click();
		await vi.waitFor(() => expect(oncomplete).toHaveBeenCalled());
		expect(api.values.get('ui.onboarded')).toBe('1');
	});

	it('preselects the update channel of the build unless one was chosen', async () => {
		for (const [version, seed, checked] of [
			['1.0.0-alpha.2', {}, 'Beta'],
			['1.0.0', {}, 'Stable'],
			['1.0.0-alpha.2', { 'update.channel': 'stable' }, 'Stable']
		] as const) {
			const api = createMockSettingsApi({ ...seed }, { version });
			const screen = await render(Onboarding, {
				api,
				theme: makeTheme(),
				platform: 'linux',
				systemLocale: 'en-US',
				oncomplete: () => {}
			});
			for (let i = 0; i < 3; i++) await page.getByRole('button', { name: 'Next' }).click();
			await expect.element(page.getByRole('heading', { name: 'Updates' })).toBeVisible();
			await expect.element(page.getByRole('radio', { name: checked })).toBeChecked();
			await screen.unmount();
		}
	});

	it('switches the language at once', async () => {
		const api = createMockSettingsApi();
		await render(Onboarding, {
			api,
			platform: 'linux',
			systemLocale: 'en-US',
			oncomplete: vi.fn()
		});
		await expect.element(page.getByText(/Your system language/)).not.toBeInTheDocument();
		await page.getByRole('radio', { name: 'Русский' }).click();
		expect(api.calls.setLanguage).toEqual([['ru']]);
	});

	it('adds the firewall hint on Windows and can be skipped', async () => {
		const api = createMockSettingsApi();
		const oncomplete = vi.fn();
		await render(Onboarding, { api, platform: 'windows', oncomplete });
		const progress = page.getByRole('list', { name: 'Step 1 of 6' });
		await expect.element(progress).toBeVisible();
		// Every dot is read as its step, never as an empty item (T-1301).
		const dots = progress.getByRole('listitem').elements();
		expect(dots).toHaveLength(6);
		for (const d of dots) expect(d.textContent?.trim()).not.toBe('');
		expect(dots[0].getAttribute('aria-current')).toBe('step');
		for (let i = 0; i < 4; i++) await page.getByRole('button', { name: 'Next' }).click();
		await expect
			.element(page.getByRole('heading', { name: 'Allow NodeTalk on your network' }))
			.toBeVisible();
		await page.getByRole('button', { name: 'Skip setup' }).click();
		await vi.waitFor(() => expect(oncomplete).toHaveBeenCalled());
		expect(api.values.get('ui.onboarded')).toBe('1');
	});

	it('shows what came over from 0.1.x and warns about running both (T-1002)', async () => {
		const api = createMockSettingsApi({}, { legacy: 'imported' });
		await render(Onboarding, { api, platform: 'linux', oncomplete: vi.fn() });
		await page.getByRole('button', { name: 'Next' }).click();
		await expect
			.element(page.getByRole('heading', { name: 'Your data from NodeTalk 0.1.x' }))
			.toBeVisible();
		await expect
			.element(page.getByText(/^Imported from NodeTalk 0\.1\.x on .+: 3 peers, 120 messages/))
			.toBeVisible();
		await expect
			.element(page.getByText('Do not run NodeTalk 0.1.x on this device'))
			.toBeVisible();
		// Right after the copy there is nothing to import again.
		await expect.element(page.getByRole('button', { name: /^Import/ })).not.toBeInTheDocument();
		await page.getByRole('button', { name: 'Next' }).click();
		await expect.element(page.getByRole('textbox', { name: 'Display name' })).toBeVisible();
	});

	it('has no import step without 0.1.x data', async () => {
		await render(Onboarding, {
			api: createMockSettingsApi(),
			platform: 'linux',
			oncomplete: vi.fn()
		});
		await page.getByRole('button', { name: 'Next' }).click();
		await expect.element(page.getByRole('textbox', { name: 'Display name' })).toBeVisible();
	});

	it('asks Android for notifications and background work (T-1102)', async () => {
		const api = createMockSettingsApi({}, { platform: 'android' });
		await render(Onboarding, { api, platform: 'android', oncomplete: vi.fn() });
		for (let i = 0; i < 4; i++) await page.getByRole('button', { name: 'Next' }).click();
		await expect.element(page.getByRole('heading', { name: 'Stay reachable' })).toBeVisible();
		const allow = page.getByRole('button', { name: 'Allow' });
		await expect.element(allow.first()).toBeVisible();
		await allow.first().click();
		await vi.waitFor(() => expect(api.calls.requestNotifications).toHaveLength(1));
		await page.getByRole('button', { name: 'Allow' }).click();
		await vi.waitFor(() => expect(api.calls.requestBatteryExemption).toHaveLength(1));
		await vi.waitFor(() => expect(page.getByText('Allowed').all()).toHaveLength(2));
	});
});
