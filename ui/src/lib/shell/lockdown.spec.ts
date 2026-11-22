import { describe, expect, it } from 'vitest';
import { keyAction, type KeyLike } from './lockdown.ts';

const k = (key: string, mods: Partial<KeyLike> = {}): KeyLike => ({
	key,
	ctrlKey: false,
	metaKey: false,
	shiftKey: false,
	altKey: false,
	...mods
});

describe('keyAction', () => {
	it('blocks browser reload, print, find, save, source and navigation', () => {
		for (const e of [
			k('F5'),
			k('r', { ctrlKey: true }),
			k('R', { ctrlKey: true, shiftKey: true }),
			k('p', { ctrlKey: true }),
			k('f', { ctrlKey: true }),
			k('g', { ctrlKey: true }),
			k('s', { ctrlKey: true }),
			k('u', { ctrlKey: true }),
			k('j', { ctrlKey: true }),
			k('ArrowLeft', { altKey: true }),
			k('ArrowRight', { altKey: true }),
			k('F7'),
			k('BrowserBack')
		]) {
			expect(keyAction(e, 'linux', false), JSON.stringify(e)).toBe('block');
		}
	});

	it('uses Cmd on macOS and Ctrl elsewhere', () => {
		expect(keyAction(k('r', { metaKey: true }), 'macos', false)).toBe('block');
		expect(keyAction(k('r', { metaKey: true }), 'linux', false)).toBeNull();
		expect(keyAction(k('r', { ctrlKey: true }), 'macos', false)).toBeNull();
	});

	it('maps zoom keys to the app scale', () => {
		expect(keyAction(k('=', { ctrlKey: true }), 'linux', false)).toBe('zoom-in');
		expect(keyAction(k('+', { ctrlKey: true, shiftKey: true }), 'linux', false)).toBe(
			'zoom-in'
		);
		expect(keyAction(k('-', { ctrlKey: true }), 'windows', false)).toBe('zoom-out');
		expect(keyAction(k('0', { metaKey: true }), 'macos', false)).toBe('zoom-reset');
	});

	it('allows devtools only in development and leaves normal keys alone', () => {
		expect(keyAction(k('F12'), 'linux', false)).toBe('block');
		expect(keyAction(k('I', { ctrlKey: true, shiftKey: true }), 'linux', false)).toBe('block');
		expect(keyAction(k('F12'), 'linux', true)).toBeNull();
		for (const e of [
			k('a'),
			k('c', { ctrlKey: true }),
			k('v', { ctrlKey: true }),
			k('Enter'),
			k('k', { ctrlKey: true })
		]) {
			expect(keyAction(e, 'linux', false)).toBeNull();
		}
	});
});

describe('keyAction on non-Latin layouts', () => {
	it('uses the physical key when the layout produces another letter', () => {
		// Ctrl+R on a Russian layout reports key "к", code "KeyR".
		expect(keyAction({ ...k('к', { ctrlKey: true }), code: 'KeyR' }, 'linux', false)).toBe(
			'block'
		);
		expect(keyAction({ ...k('к'), code: 'KeyR' }, 'linux', false)).toBeNull();
	});
});
