import { describe, expect, it } from 'vitest';
import { contrastRatio } from './color.ts';
import {
	BUILTIN_PALETTES,
	DEFAULT_THEME,
	TOKEN_NAMES,
	buildTokens,
	paletteFor,
	resolveDark,
	validateUserTheme,
	type ThemeSettings
} from './theme.ts';

describe('theme', () => {
	it('resolves the effective mode', () => {
		expect(resolveDark('system', true)).toBe(true);
		expect(resolveDark('system', false)).toBe(false);
		expect(resolveDark('light', true)).toBe(false);
		expect(resolveDark('dark', false)).toBe(true);
	});

	it('picks the preferred palette for the effective mode', () => {
		const s: ThemeSettings = {
			...DEFAULT_THEME,
			paletteLight: 'sepia',
			paletteDark: 'midnight'
		};
		expect(paletteFor(s, false).id).toBe('sepia');
		expect(paletteFor(s, true).id).toBe('midnight');
		expect(paletteFor({ ...s, paletteDark: 'nope' }, true).id).toBe('dark');
	});

	it('every built-in palette defines every token', () => {
		for (const p of BUILTIN_PALETTES) {
			const tokens = buildTokens(p, DEFAULT_THEME);
			for (const name of TOKEN_NAMES) expect(tokens[name], `${p.id} --${name}`).toBeTruthy();
		}
	});

	it('every built-in palette meets WCAG AA (high contrast: AAA)', () => {
		for (const p of BUILTIN_PALETTES) {
			const t = buildTokens(p, DEFAULT_THEME);
			const min = p.id.startsWith('high-contrast') ? 7 : 4.5;
			const pairs: [string, string, string][] = [
				['text/bg', t.text, t.bg],
				['text/surface-1', t.text, t['surface-1']],
				['text/surface-2', t.text, t['surface-2']],
				['text-muted/bg', t['text-muted'], t.bg],
				['text-muted/surface-1', t['text-muted'], t['surface-1']],
				['bubble-in', t['bubble-in-text'], t['bubble-in']],
				['bubble-out', t['bubble-out-text'], t['bubble-out']],
				['accent-text/accent', t['accent-text'], t.accent],
				['danger/bg', t.danger, t.bg]
			];
			for (const [label, fg, bg] of pairs) {
				expect(
					contrastRatio(fg, bg),
					`${p.id} ${label} ${fg} on ${bg}`
				).toBeGreaterThanOrEqual(min);
			}
		}
	});

	it('derives accent shades and readable accent text from a custom accent', () => {
		const dark = BUILTIN_PALETTES.find((p) => p.id === 'dark')!;
		const t = buildTokens(dark, { ...DEFAULT_THEME, accent: '#ffd54f' });
		expect(t.accent).toBe('#ffd54f');
		expect(t['accent-text']).toBe('#111111');
		expect(t['accent-hover']).not.toBe(t.accent);
		expect(t['focus-ring']).toContain('#ffd54f');
	});

	it('maps density and scale to numbers', () => {
		const light = BUILTIN_PALETTES[0];
		expect(buildTokens(light, { ...DEFAULT_THEME, density: 'compact' }).density).toBe('0.8');
		expect(buildTokens(light, { ...DEFAULT_THEME, density: 'comfortable' }).density).toBe(
			'1.2'
		);
		expect(buildTokens(light, { ...DEFAULT_THEME, scale: 125 }).scale).toBe('1.25');
		expect(buildTokens(light, { ...DEFAULT_THEME, scale: 300 }).scale).toBe('1.5');
	});

	it('validates user themes', () => {
		const ok = validateUserTheme({
			name: 'Mine',
			kind: 'dark',
			colors: { bg: '#000000', text: '#ffffff' }
		});
		expect(ok.ok).toBe(true);
		const bad = [
			{},
			{ name: '', kind: 'dark', colors: {} },
			{ name: 'x', kind: 'blue', colors: {} },
			{ name: 'x', kind: 'dark', colors: { bg: 'black' } },
			{ name: 'x', kind: 'dark', colors: { unknown: '#000000' } },
			'not an object'
		];
		for (const b of bad) expect(validateUserTheme(b).ok, JSON.stringify(b)).toBe(false);
	});
});
