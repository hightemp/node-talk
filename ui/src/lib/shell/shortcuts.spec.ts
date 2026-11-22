import { describe, expect, it, vi } from 'vitest';
import { ShortcutRegistry, latinKey, matchesShortcut, type KeyEventLike } from './shortcuts.ts';

const k = (key: string, mods: Partial<KeyEventLike> = {}): KeyEventLike => ({
	key,
	ctrlKey: false,
	metaKey: false,
	shiftKey: false,
	altKey: false,
	...mods
});

describe('latinKey', () => {
	it('falls back to the physical key for non-Latin layouts only', () => {
		expect(latinKey(k('K'))).toBe('k');
		expect(latinKey(k('л', { code: 'KeyK' }))).toBe('k');
		expect(latinKey(k('.', { code: 'Slash' }))).toBe('.'); // ASCII wins (other layouts)
		expect(latinKey(k('б', { code: 'Comma' }))).toBe(',');
		expect(latinKey(k('ё', { code: 'Backquote' }))).toBe('`');
		expect(latinKey(k('1', { code: 'Digit1' }))).toBe('1');
		expect(latinKey(k('ArrowUp', { code: 'ArrowUp' }))).toBe('ArrowUp');
	});
});

describe('matchesShortcut', () => {
	it('maps Mod to Cmd on macOS and Ctrl elsewhere', () => {
		expect(matchesShortcut(k('k', { ctrlKey: true }), 'Mod+K', 'linux')).toBe(true);
		expect(matchesShortcut(k('k', { metaKey: true }), 'Mod+K', 'macos')).toBe(true);
		expect(matchesShortcut(k('k', { ctrlKey: true }), 'Mod+K', 'macos')).toBe(false);
		expect(matchesShortcut(k('Tab', { ctrlKey: true }), 'Ctrl+Tab', 'macos')).toBe(true);
	});

	it('requires the exact modifier set', () => {
		expect(matchesShortcut(k('k', { ctrlKey: true, shiftKey: true }), 'Mod+K', 'linux')).toBe(
			false
		);
		expect(
			matchesShortcut(k('K', { ctrlKey: true, shiftKey: true }), 'Mod+Shift+K', 'linux')
		).toBe(true);
		expect(matchesShortcut(k('ArrowUp', { altKey: true }), 'Alt+ArrowUp', 'windows')).toBe(
			true
		);
		expect(matchesShortcut(k('ArrowUp'), 'Alt+ArrowUp', 'windows')).toBe(false);
	});

	it('works on a Russian layout', () => {
		expect(matchesShortcut(k('л', { ctrlKey: true, code: 'KeyK' }), 'Mod+K', 'linux')).toBe(
			true
		);
		const slash = k('.', { ctrlKey: true, code: 'Slash' });
		expect(matchesShortcut(slash, 'Mod+/', 'linux')).toBe(false);
		expect(matchesShortcut(slash, 'Mod+/', 'linux', true)).toBe(true);
	});

	it('prefers the character, then falls back to the physical key', () => {
		const r = new ShortcutRegistry('linux');
		const help = vi.fn();
		const dot = vi.fn();
		r.register({ id: 'help', keys: ['Mod+/'], run: help });
		// Russian layout: the physical "/" key types ".".
		expect(r.handle(k('.', { ctrlKey: true, code: 'Slash' }))).toBe(true);
		expect(help).toHaveBeenCalledOnce();
		r.register({ id: 'dot', keys: ['Mod+.'], run: dot });
		r.handle(k('.', { ctrlKey: true, code: 'Slash' }));
		expect(dot).toHaveBeenCalledOnce();
		expect(help).toHaveBeenCalledOnce();
	});
});

describe('ShortcutRegistry', () => {
	const input = () => ({ tagName: 'INPUT', type: 'text' }) as unknown as EventTarget;

	it('runs the matching shortcut and reports it as handled', () => {
		const r = new ShortcutRegistry('linux');
		const run = vi.fn();
		r.register({ id: 'palette', keys: ['Mod+K'], run });
		expect(r.handle(k('k', { ctrlKey: true }))).toBe(true);
		expect(run).toHaveBeenCalledOnce();
		expect(r.handle(k('j', { ctrlKey: true }))).toBe(false);
	});

	it('lets the latest registration win and unregisters cleanly', () => {
		const r = new ShortcutRegistry('linux');
		const a = vi.fn();
		const b = vi.fn();
		r.register({ id: 'a', keys: ['Mod+F'], run: a });
		const off = r.register({ id: 'b', keys: ['Mod+F'], run: b });
		r.handle(k('f', { ctrlKey: true }));
		expect(b).toHaveBeenCalledOnce();
		off();
		r.handle(k('f', { ctrlKey: true }));
		expect(a).toHaveBeenCalledOnce();
		expect(r.list().map((s) => s.id)).toEqual(['a']);
	});

	it('skips disabled shortcuts and plain keys while typing', () => {
		const r = new ShortcutRegistry('linux');
		const plain = vi.fn();
		const mod = vi.fn();
		r.register({ id: 'plain', keys: ['?'], run: plain });
		r.register({ id: 'mod', keys: ['Mod+K'], run: mod });
		r.register({ id: 'off', keys: ['Mod+J'], run: mod, when: () => false });
		expect(r.handle({ ...k('?'), target: input() })).toBe(false);
		expect(r.handle({ ...k('k', { ctrlKey: true }), target: input() })).toBe(true);
		expect(r.handle(k('?'))).toBe(true);
		expect(r.handle(k('j', { ctrlKey: true }))).toBe(false);
		expect(r.handle({ ...k('k', { ctrlKey: true }), isComposing: true })).toBe(false);
		expect(plain).toHaveBeenCalledOnce();
		expect(mod).toHaveBeenCalledOnce();
	});

	it('installs on a window and prevents the default action', () => {
		const r = new ShortcutRegistry('linux');
		const run = vi.fn();
		r.register({ id: 'x', keys: ['Mod+K'], run });
		const target = new EventTarget() as unknown as Window;
		const off = r.install(target);
		const e = Object.assign(
			new Event('keydown', { cancelable: true }),
			k('k', { ctrlKey: true })
		);
		target.dispatchEvent(e);
		expect(run).toHaveBeenCalledOnce();
		expect(e.defaultPrevented).toBe(true);
		off();
		target.dispatchEvent(Object.assign(new Event('keydown'), k('k', { ctrlKey: true })));
		expect(run).toHaveBeenCalledOnce();
	});
});
