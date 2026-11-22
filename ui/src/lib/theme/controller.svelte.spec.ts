import { describe, expect, it, vi } from 'vitest';
import { ThemeController, settingsFromStored, THEME_KEYS } from './controller.svelte.ts';
import { DEFAULT_THEME } from './theme.ts';

function media(dark: boolean) {
	const listeners = new Set<(e: { matches: boolean }) => void>();
	return {
		matches: dark,
		addEventListener: (_: string, l: (e: { matches: boolean }) => void) => listeners.add(l),
		removeEventListener: (_: string, l: (e: { matches: boolean }) => void) =>
			listeners.delete(l),
		flip(next: boolean) {
			this.matches = next;
			listeners.forEach((l) => l({ matches: next }));
		}
	};
}

describe('ThemeController', () => {
	it('parses stored settings with safe fallbacks', () => {
		const stored: Record<string, string> = {
			[THEME_KEYS.mode]: 'dark',
			[THEME_KEYS.accent]: '#ffd54f',
			[THEME_KEYS.density]: 'compact',
			[THEME_KEYS.scale]: '125'
		};
		const s = settingsFromStored((k) => stored[k] ?? null);
		expect(s).toEqual({
			...DEFAULT_THEME,
			mode: 'dark',
			accent: '#ffd54f',
			density: 'compact',
			scale: 125
		});
		const junk = settingsFromStored((k) =>
			k === THEME_KEYS.mode ? 'purple' : k === THEME_KEYS.scale ? 'big' : null
		);
		expect(junk).toEqual(DEFAULT_THEME);
	});

	it('follows the system theme and applies tokens to the root', async () => {
		const m = media(false);
		const root = document.createElement('div');
		const persist = vi.fn(() => Promise.resolve());
		const windowBg = vi.fn(() => Promise.resolve());
		const ctl = new ThemeController(DEFAULT_THEME, { persist, windowBg, media: m });
		const stop = ctl.attach(root);
		expect(root.dataset.theme).toBe('light');
		expect(root.style.getPropertyValue('--bg')).toBe('#f6f7f9');
		m.flip(true);
		await Promise.resolve();
		expect(ctl.dark).toBe(true);
		expect(root.dataset.theme).toBe('dark');
		expect(root.style.getPropertyValue('--bg')).toBe('#16181c');
		expect(windowBg).toHaveBeenLastCalledWith('#16181c');
		stop();
	});

	it('updates persist only the changed keys', async () => {
		const persist = vi.fn<(key: string, value: string) => Promise<void>>(() =>
			Promise.resolve()
		);
		const ctl = new ThemeController(DEFAULT_THEME, {
			persist,
			windowBg: () => Promise.resolve(),
			media: media(false)
		});
		await ctl.update({ density: 'comfortable', accent: '#123456' });
		expect(persist.mock.calls).toEqual([
			[THEME_KEYS.accent, '#123456'],
			[THEME_KEYS.density, 'comfortable']
		]);
		expect(ctl.tokens.density).toBe('1.2');
		await ctl.update({ accent: null });
		expect(persist).toHaveBeenLastCalledWith(THEME_KEYS.accent, '');
	});
});
