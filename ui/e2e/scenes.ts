// Screens of the demo app, shared by the accessibility and visual tests.
import { expect, type Page } from '@playwright/test';

export interface Look {
	mode?: 'light' | 'dark';
	palette?: string;
	density?: 'compact' | 'cozy' | 'comfortable';
	language?: 'en' | 'ru';
}

/** Demo URL with seeded settings (see `demoSeed` in settings/api.ts). */
export function demoUrl(look: Look = {}, extra: Record<string, string> = {}): string {
	// `calm`: no timed demo events; `prompt` brings the trust request back.
	const q = new URLSearchParams('prompt' in extra ? {} : { calm: '' });
	for (const [k, v] of Object.entries(extra)) if (k !== 'prompt') q.set(k, v);
	const mode = look.mode ?? 'light';
	q.set('ui.theme_mode', mode);
	if (look.palette) q.set(mode === 'dark' ? 'ui.palette_dark' : 'ui.palette_light', look.palette);
	if (look.density) q.set('ui.density', look.density);
	q.set('i18n.language', look.language ?? 'en');
	return `/?${q}`;
}

/** Fixed clock so relative times and dates do not drift between runs. */
export const NOW = new Date('2026-03-02T10:30:00Z');

export async function open(page: Page, look: Look = {}, extra: Record<string, string> = {}) {
	await page.clock.setFixedTime(NOW);
	await page.goto(demoUrl(look, extra));
	if ('onboarding' in extra) await expect(page.locator('.first-run')).toBeVisible();
	else await expect(page.getByRole('navigation').first()).toBeVisible();
}

export type Scene = {
	name: string;
	extra?: Record<string, string>;
	go?: (page: Page) => Promise<void>;
	/** A floating menu is open: it lives outside the landmarks by design. */
	popup?: boolean;
};

const nav = (page: Page, label: string) =>
	page.getByRole('navigation').getByRole('button', { name: label, exact: true }).click();

export const openChat = async (page: Page, peer = 'Alice') => {
	await page.getByRole('button', { name: new RegExp(`^${peer}(\\s|$)`) }).click();
	await expect(page.getByRole('main').getByRole('heading', { name: peer })).toBeVisible();
};

export const SETTINGS_SECTIONS = [
	'Profile',
	'Appearance',
	'Chat',
	'Files',
	'Sharing',
	'Notifications',
	'System',
	'Network',
	'Peers and trust',
	'Language',
	'Data',
	'Updates',
	'About'
];

export const SCENES: Scene[] = [
	{ name: 'chats-empty' },
	{ name: 'chat', go: (p) => openChat(p) },
	{ name: 'chat-legacy-peer', go: (p) => openChat(p, 'carol-desk') },
	{ name: 'chat-unknown-peer', go: (p) => openChat(p, 'Дмитрий') },
	{
		name: 'peer-menu',
		go: async (p) => {
			await p.getByRole('button', { name: 'More actions for Alice' }).click();
			await expect(p.getByRole('menu')).toBeVisible();
		},
		popup: true
	},
	{
		name: 'palette',
		go: async (p) => {
			await p.getByRole('button', { name: /Search or run a command/ }).click();
			await expect(p.getByRole('dialog')).toBeVisible();
		}
	},
	{
		name: 'add-by-ip',
		go: async (p) => {
			await p.getByRole('button', { name: 'Add by IP address' }).click();
			await expect(p.getByRole('dialog')).toBeVisible();
		}
	},
	{ name: 'files', go: (p) => nav(p, 'Files') },
	{
		name: 'files-grid',
		go: async (p) => {
			await nav(p, 'Files');
			const left = p.getByRole('region', { name: 'Left pane' });
			await left.getByRole('button', { name: 'Grid' }).click();
			await expect(left.locator('img').first()).toBeVisible();
		}
	},
	{ name: 'transfers', go: (p) => nav(p, 'Transfers') },
	{ name: 'events', go: (p) => nav(p, 'Event log') },
	...SETTINGS_SECTIONS.map((section) => ({
		name: `settings-${section.toLowerCase()}`,
		go: async (p: Page) => {
			await nav(p, 'Settings');
			// Within the settings sections ("Files" is also in the rail).
			const sections = p.getByRole('navigation', { name: 'Sections' });
			await sections
				.getByRole('tab', { name: section, exact: true })
				.or(sections.getByRole('button', { name: section, exact: true }))
				.first()
				.click();
		}
	})),
	{
		// T-1505: one share being set up (the demo has no folder picker).
		name: 'sharing-editor',
		go: async (p) => {
			await nav(p, 'Settings');
			await p.getByRole('button', { name: 'Sharing', exact: true }).first().click();
			await p.getByRole('button', { name: 'Share the whole computer…' }).click();
			await p.getByRole('button', { name: 'Share everything' }).click();
			await p
				.getByRole('checkbox', { name: /^Access for / })
				.first()
				.click();
			await expect(p.getByRole('dialog', { name: 'Shared folder' })).toBeVisible();
		}
	},
	{
		name: 'trust-prompt',
		extra: { prompt: '' },
		go: async (p) => {
			await expect(p.getByRole('region', { name: 'Trust requests' })).toBeVisible();
		}
	},
	{ name: 'onboarding', extra: { onboarding: '' } },
	{ name: 'share', extra: { share: '' } },
	{ name: 'discovery-failed', extra: { 'discovery-failed': '' } }
];
