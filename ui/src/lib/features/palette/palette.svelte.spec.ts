import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { NavState } from '#lib/shell/nav.svelte.ts';
import Palette from './Palette.svelte';
import ShortcutsHelp from './ShortcutsHelp.svelte';
import { buildCommands, type CommandContext } from './commands.ts';

function setup() {
	const nav = new NavState();
	let dnd = false;
	const c: CommandContext = {
		nav,
		chatIds: () => ['p1', 'p2'],
		openPalette: vi.fn(),
		openHelp: vi.fn(),
		openAddPeer: vi.fn(),
		openChatSearch: vi.fn(),
		openGlobalSearch: vi.fn(),
		dnd: () => dnd,
		setDnd: (on) => (dnd = on),
		dark: () => true,
		setDark: vi.fn(),
		zoom: vi.fn()
	};
	return { nav, c, commands: buildCommands(c) };
}

const peers = [
	{ id: 'p1', name: 'Alice', online: true },
	{ id: 'p2', name: 'Bob', online: false }
];

describe('command palette', () => {
	it('lists peers and commands, filters as you type and runs on Enter', async () => {
		const { nav, commands } = setup();
		const onopenchat = vi.fn();
		await render(Palette, { open: true, commands, peers, onopenchat, platform: 'linux' });
		const input = page.getByRole('combobox');
		await expect.element(input).toHaveFocus();
		await expect.element(page.getByRole('option', { name: /Alice/ })).toBeVisible();
		await expect.element(page.getByRole('option', { name: /Open settings/ })).toBeVisible();
		await expect.element(page.getByText('Ctrl+,')).toBeVisible();
		// The palette never lists itself.
		expect(page.getByRole('option', { name: /Command palette/ }).query()).toBeNull();
		await userEvent.keyboard('sett');
		await vi.waitFor(() => expect(page.getByRole('option').all()).toHaveLength(1));
		expect(page.getByRole('option', { name: /Alice/ }).query()).toBeNull();
		await userEvent.keyboard('{Enter}');
		await vi.waitFor(() => expect(nav.section).toBe('settings'));
		await expect.element(input).not.toBeInTheDocument();
	});

	it('opens a chat with a peer and supports arrow keys', async () => {
		const { commands } = setup();
		const onopenchat = vi.fn();
		await render(Palette, { open: true, commands, peers, onopenchat, platform: 'linux' });
		await expect.element(page.getByRole('combobox')).toHaveFocus();
		await expect
			.element(page.getByRole('option', { name: /Alice/ }))
			.toHaveAttribute('aria-selected', 'true');
		await userEvent.keyboard('{ArrowDown}');
		await expect
			.element(page.getByRole('option', { name: /Bob/ }))
			.toHaveAttribute('aria-selected', 'true');
		await userEvent.keyboard('{Enter}');
		await vi.waitFor(() => expect(onopenchat).toHaveBeenCalledWith('p2'));
	});

	it('names the result list and reads each peer once (T-1301)', async () => {
		const { commands } = setup();
		await render(Palette, {
			open: true,
			commands,
			peers,
			onopenchat: vi.fn(),
			platform: 'linux'
		});
		await expect.element(page.getByRole('listbox', { name: 'Results' })).toBeInTheDocument();
		await expect
			.element(page.getByRole('option', { name: 'Alice', exact: true }))
			.toBeVisible();
	});

	it('shows an empty state when nothing matches', async () => {
		const { commands } = setup();
		await render(Palette, {
			open: true,
			commands,
			peers,
			onopenchat: vi.fn(),
			platform: 'linux'
		});
		await userEvent.keyboard('qqqqq');
		await expect.element(page.getByText('Nothing found')).toBeVisible();
	});
});

describe('shortcuts help', () => {
	it('lists every shortcut by group with platform keys', async () => {
		const { commands } = setup();
		await render(ShortcutsHelp, { open: true, commands, platform: 'macos' });
		await expect
			.element(page.getByRole('dialog', { name: 'Keyboard shortcuts' }))
			.toBeVisible();
		await expect.element(page.getByText('⌘K')).toBeVisible();
		await expect.element(page.getByText('⌘,')).toBeVisible();
		await expect.element(page.getByText('⌃Tab')).toBeVisible();
		await expect.element(page.getByRole('heading', { name: 'Navigation' })).toBeVisible();
		await expect.element(page.getByText('Reset zoom')).toBeVisible();
	});
});
