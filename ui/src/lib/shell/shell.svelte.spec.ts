import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';

const win = vi.hoisted(() => ({
	minimize: vi.fn(() => Promise.resolve()),
	toggleMaximize: vi.fn(() => Promise.resolve()),
	close: vi.fn(() => Promise.resolve()),
	isMaximized: vi.fn(() => Promise.resolve(false)),
	onResized: vi.fn(() => Promise.resolve(() => {})),
	startResizeDragging: vi.fn(() => Promise.resolve())
}));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => win }));

const { default: Titlebar } = await import('./Titlebar.svelte');
const { default: Rail } = await import('./Rail.svelte');
const { NavState } = await import('./nav.svelte.ts');

describe('titlebar', () => {
	// Desktop width: the network label hides below 720 px (FR-U2).
	beforeEach(async () => {
		await page.viewport(1280, 800);
	});

	it('draws window controls on Windows/Linux and drives the window', async () => {
		await render(Titlebar, {
			custom: true,
			platform: 'linux',
			online: 3,
			dnd: false,
			ondnd: () => {},
			onpalette: () => {}
		});
		await expect.element(page.getByText('3 peers online')).toBeVisible();
		await page.getByRole('button', { name: 'Minimize' }).click();
		await page.getByRole('button', { name: 'Maximize' }).click();
		await page.getByRole('button', { name: 'Close' }).click();
		expect(win.minimize).toHaveBeenCalled();
		expect(win.toggleMaximize).toHaveBeenCalled();
		expect(win.close).toHaveBeenCalled();
	});

	it('has a minimal variant with only the drag area and window buttons', async () => {
		const { container } = await render(Titlebar, {
			custom: true,
			platform: 'windows',
			minimal: true
		});
		await expect.element(page.getByRole('button', { name: 'Close' })).toBeVisible();
		expect(page.getByText(/online/).query()).toBeNull();
		expect(page.getByRole('button', { name: /Search or run/ }).query()).toBeNull();
		expect(container.querySelector('.fill')?.hasAttribute('data-tauri-drag-region')).toBe(true);
	});

	it('keeps native traffic lights on macOS', async () => {
		const { container } = await render(Titlebar, {
			custom: true,
			platform: 'macos',
			online: 0,
			dnd: false,
			ondnd: () => {},
			onpalette: () => {}
		});
		expect(page.getByRole('button', { name: 'Minimize' }).query()).toBeNull();
		expect(container.querySelector('.titlebar')?.classList.contains('traffic-lights')).toBe(
			true
		);
		await expect.element(page.getByText('Nobody online yet')).toBeVisible();
	});

	it('has no drag region or window buttons with the system titlebar', async () => {
		const { container } = await render(Titlebar, {
			custom: false,
			platform: 'windows',
			online: 1,
			dnd: true,
			ondnd: () => {},
			onpalette: () => {}
		});
		expect(container.querySelector('[data-tauri-drag-region]')).toBeNull();
		expect(page.getByRole('button', { name: 'Close' }).query()).toBeNull();
		await expect
			.element(page.getByRole('button', { name: 'Do not disturb is on' }))
			.toHaveAttribute('aria-pressed', 'true');
	});

	it('opens the command palette and toggles DND', async () => {
		const onpalette = vi.fn();
		const ondnd = vi.fn();
		await render(Titlebar, {
			custom: true,
			platform: 'linux',
			online: 1,
			dnd: false,
			ondnd,
			onpalette
		});
		await page.getByRole('button', { name: /Search or run a command/ }).click();
		await page.getByRole('button', { name: 'Turn on do not disturb' }).click();
		expect(onpalette).toHaveBeenCalled();
		expect(ondnd).toHaveBeenCalledWith(true);
	});
});

describe('rail', () => {
	it('navigates between sections and shows the unread badge', async () => {
		const nav = new NavState();
		await render(Rail, { nav, unread: 4, me: { id: 'me', name: 'Me' } });
		const chats = page.getByRole('button', { name: /Chats/ });
		await expect.element(chats).toHaveAttribute('aria-current', 'page');
		await expect.element(page.getByText('4')).toBeVisible();
		await page.getByRole('button', { name: 'Settings' }).click();
		expect(nav.section).toBe('settings');
	});
});
