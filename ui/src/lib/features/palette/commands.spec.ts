import { describe, expect, it, vi } from 'vitest';
import { NavState } from '#lib/shell/nav.svelte.ts';
import { ShortcutRegistry } from '#lib/shell/shortcuts.ts';
import { bindShortcuts, buildCommands, neighborChat, type CommandContext } from './commands.ts';

function ctx(over: Partial<CommandContext> = {}): CommandContext {
	let dnd = false;
	let dark = true;
	return {
		nav: new NavState(),
		chatIds: () => ['a', 'b', 'c'],
		openPalette: vi.fn(),
		openHelp: vi.fn(),
		openAddPeer: vi.fn(),
		openChatSearch: vi.fn(),
		openGlobalSearch: vi.fn(),
		dnd: () => dnd,
		setDnd: (on) => (dnd = on),
		dark: () => dark,
		setDark: (d) => (dark = d),
		zoom: vi.fn(),
		...over
	};
}

const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({
	key: k,
	ctrlKey: false,
	metaKey: false,
	shiftKey: false,
	altKey: false,
	...mods
});

describe('neighborChat', () => {
	it('cycles through the visible chat list', () => {
		expect(neighborChat(['a', 'b', 'c'], 'b', 1)).toBe('c');
		expect(neighborChat(['a', 'b', 'c'], 'c', 1)).toBe('a');
		expect(neighborChat(['a', 'b', 'c'], 'a', -1)).toBe('c');
		expect(neighborChat(['a', 'b', 'c'], null, 1)).toBe('a');
		expect(neighborChat(['a', 'b', 'c'], null, -1)).toBe('c');
		expect(neighborChat(['a', 'b'], 'gone', 1)).toBe('a');
		expect(neighborChat([], 'a', 1)).toBeNull();
	});
});

describe('commands', () => {
	it('have unique ids and unique shortcuts with English titles', () => {
		const cmds = buildCommands(ctx());
		const ids = cmds.map((c) => c.id);
		expect(new Set(ids).size).toBe(ids.length);
		const keys = cmds.flatMap((c) => c.keys ?? []);
		expect(new Set(keys).size).toBe(keys.length);
		for (const c of cmds) expect(c.title()).not.toMatch(/^cmd\./);
		expect(keys).toEqual(
			expect.arrayContaining(['Mod+K', 'Mod+/', 'Mod+,', 'Ctrl+Tab', 'Mod+N'])
		);
	});

	it('offer in-chat search only with an open chat (T-811)', () => {
		const c = ctx();
		const cmds = buildCommands(c);
		const chat = cmds.find((x) => x.id === 'search.chat')!;
		expect(chat.keys).toEqual(['Mod+F']);
		expect(chat.when!()).toBe(false);
		c.nav.openChat('a');
		expect(chat.when!()).toBe(true);
		chat.run();
		expect(c.openChatSearch).toHaveBeenCalled();
		const all = cmds.find((x) => x.id === 'search.global')!;
		expect(all.keys).toEqual(['Mod+Shift+F']);
		all.run();
		expect(c.openGlobalSearch).toHaveBeenCalled();
	});

	it('drive navigation, DND, theme and zoom', () => {
		const c = ctx();
		const cmds = buildCommands(c);
		const run = (id: string) => cmds.find((x) => x.id === id)!.run();
		run('go.settings');
		expect(c.nav.section).toBe('settings');
		run('chat.next');
		expect(c.nav.peerId).toBe('a');
		run('chat.prev');
		expect(c.nav.peerId).toBe('c');
		const dnd = cmds.find((x) => x.id === 'dnd.toggle')!;
		expect(dnd.title()).toBe('Turn on do not disturb');
		dnd.run();
		expect(c.dnd()).toBe(true);
		expect(dnd.title()).toBe('Turn off do not disturb');
		const theme = cmds.find((x) => x.id === 'theme.toggle')!;
		expect(theme.title()).toBe('Switch to light theme');
		theme.run();
		expect(c.dark()).toBe(false);
		run('zoom.in');
		expect(c.zoom).toHaveBeenCalledWith('zoom-in');
	});

	it('bind shortcuts, except the ones another module owns', () => {
		const c = ctx();
		const r = new ShortcutRegistry('linux');
		const off = bindShortcuts(r, buildCommands(c));
		expect(r.handle(key('k', { ctrlKey: true }))).toBe(true);
		expect(c.openPalette).toHaveBeenCalledOnce();
		expect(r.handle(key('ArrowDown', { altKey: true }))).toBe(true);
		expect(c.nav.peerId).toBe('a');
		expect(r.handle(key('=', { ctrlKey: true }))).toBe(false); // zoom lives in the lockdown
		off();
		expect(r.list()).toEqual([]);
	});

	it('skip chat switching when there are no chats', () => {
		const c = ctx({ chatIds: () => [] });
		const next = buildCommands(c).find((x) => x.id === 'chat.next')!;
		expect(next.when?.()).toBe(false);
	});
});
