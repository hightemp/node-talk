// Theme engine (T-703, PRD §5.6): palettes -> semantic CSS custom
// properties. Pure functions; applying them to the DOM is one call.
import { mix, parseHex, readableTextOn, withAlpha } from './color.ts';

export type ThemeMode = 'system' | 'light' | 'dark';
export type Density = 'compact' | 'cozy' | 'comfortable';

export interface ThemeSettings {
	mode: ThemeMode;
	paletteLight: string;
	paletteDark: string;
	/** Custom accent `#rrggbb`, or `null` for the palette's own. */
	accent: string | null;
	density: Density;
	/** UI scale in percent, 80..150. */
	scale: number;
}

export const DEFAULT_THEME: ThemeSettings = {
	mode: 'system',
	paletteLight: 'light',
	paletteDark: 'dark',
	accent: null,
	density: 'cozy',
	scale: 100
};

/** Colors a palette defines; everything else is derived. */
export const PALETTE_COLORS = [
	'bg',
	'surface-1',
	'surface-2',
	'surface-3',
	'border',
	'border-strong',
	'text',
	'text-muted',
	'text-faint',
	'accent',
	'danger',
	'warning',
	'success',
	'bubble-in',
	'scrollbar'
] as const;
export type PaletteColor = (typeof PALETTE_COLORS)[number];

/** Every CSS custom property the engine sets (as `--name`). */
export const TOKEN_NAMES = [
	...PALETTE_COLORS,
	'accent-hover',
	'accent-soft',
	'accent-text',
	'focus-ring',
	'selection',
	'bubble-in-text',
	'bubble-out',
	'bubble-out-text',
	'scrollbar-hover',
	'overlay',
	'shadow',
	'density',
	'scale'
] as const;
export type TokenName = (typeof TOKEN_NAMES)[number];
export type Tokens = Record<TokenName, string>;

export interface Palette {
	id: string;
	/** Message catalog key (built-ins) or the user theme's own name. */
	label: string;
	kind: 'light' | 'dark';
	colors: Record<PaletteColor, string>;
}

export const BUILTIN_PALETTES: Palette[] = [
	{
		id: 'light',
		label: 'theme.light',
		kind: 'light',
		colors: {
			bg: '#f6f7f9',
			'surface-1': '#ffffff',
			'surface-2': '#eef0f3',
			'surface-3': '#e3e6eb',
			border: '#d9dde3',
			'border-strong': '#b8bec8',
			text: '#16181c',
			'text-muted': '#59606c',
			'text-faint': '#8a909a',
			accent: '#0b7a6b',
			danger: '#c62828',
			warning: '#9a5b00',
			success: '#2e7d32',
			'bubble-in': '#ffffff',
			scrollbar: '#c4c9d1'
		}
	},
	{
		id: 'sepia',
		label: 'theme.sepia',
		kind: 'light',
		colors: {
			bg: '#f4ecd8',
			'surface-1': '#fbf5e6',
			'surface-2': '#ece2c8',
			'surface-3': '#e2d6b8',
			border: '#d8c9a6',
			'border-strong': '#b9a67e',
			text: '#3b2f20',
			'text-muted': '#665540',
			'text-faint': '#968466',
			accent: '#7a4e10',
			danger: '#a8321e',
			warning: '#8a5300',
			success: '#3f6b2a',
			'bubble-in': '#fbf5e6',
			scrollbar: '#cdbb94'
		}
	},
	{
		id: 'high-contrast-light',
		label: 'theme.high_contrast_light',
		kind: 'light',
		colors: {
			bg: '#ffffff',
			'surface-1': '#ffffff',
			'surface-2': '#f2f2f2',
			'surface-3': '#e6e6e6',
			border: '#000000',
			'border-strong': '#000000',
			text: '#000000',
			'text-muted': '#333333',
			'text-faint': '#595959',
			accent: '#004d40',
			danger: '#9b0000',
			warning: '#6b4000',
			success: '#1b5e20',
			'bubble-in': '#f2f2f2',
			scrollbar: '#000000'
		}
	},
	{
		id: 'dark',
		label: 'theme.dark',
		kind: 'dark',
		colors: {
			bg: '#16181c',
			'surface-1': '#1e2126',
			'surface-2': '#262a30',
			'surface-3': '#30353c',
			border: '#343941',
			'border-strong': '#4a515b',
			text: '#e8eaed',
			'text-muted': '#a3a9b3',
			'text-faint': '#717883',
			accent: '#3cc4ae',
			danger: '#ff6b6b',
			warning: '#f2b84b',
			success: '#5fd07a',
			'bubble-in': '#262a30',
			scrollbar: '#454b55'
		}
	},
	{
		id: 'graphite',
		label: 'theme.graphite',
		kind: 'dark',
		colors: {
			bg: '#1f1f1f',
			'surface-1': '#262626',
			'surface-2': '#2e2e2e',
			'surface-3': '#383838',
			border: '#3d3d3d',
			'border-strong': '#555555',
			text: '#ececec',
			'text-muted': '#ababab',
			'text-faint': '#7a7a7a',
			accent: '#8ab4f8',
			danger: '#ff7a70',
			warning: '#f5c063',
			success: '#7ccf8a',
			'bubble-in': '#2e2e2e',
			scrollbar: '#4a4a4a'
		}
	},
	{
		id: 'midnight',
		label: 'theme.midnight',
		kind: 'dark',
		colors: {
			bg: '#0d1321',
			'surface-1': '#131b2e',
			'surface-2': '#1b2540',
			'surface-3': '#24304f',
			border: '#263252',
			'border-strong': '#3a4a73',
			text: '#e6ecf5',
			'text-muted': '#9eabc4',
			'text-faint': '#6b7896',
			accent: '#7aa2ff',
			danger: '#ff7b8a',
			warning: '#f3c06b',
			success: '#6fd39a',
			'bubble-in': '#1b2540',
			scrollbar: '#33416a'
		}
	},
	{
		id: 'high-contrast-dark',
		label: 'theme.high_contrast_dark',
		kind: 'dark',
		colors: {
			bg: '#000000',
			'surface-1': '#0a0a0a',
			'surface-2': '#141414',
			'surface-3': '#1f1f1f',
			border: '#ffffff',
			'border-strong': '#ffffff',
			text: '#ffffff',
			'text-muted': '#d0d0d0',
			'text-faint': '#a6a6a6',
			accent: '#66ffe0',
			danger: '#ff8080',
			warning: '#ffd166',
			success: '#7dff9b',
			'bubble-in': '#141414',
			scrollbar: '#ffffff'
		}
	}
];

export function resolveDark(mode: ThemeMode, systemDark: boolean): boolean {
	return mode === 'system' ? systemDark : mode === 'dark';
}

function findPalette(id: string, kind: 'light' | 'dark', extra: Palette[]): Palette | undefined {
	return [...extra, ...BUILTIN_PALETTES].find((p) => p.id === id && p.kind === kind);
}

/** The palette for the effective mode, falling back to the default one. */
export function paletteFor(s: ThemeSettings, dark: boolean, extra: Palette[] = []): Palette {
	const kind = dark ? 'dark' : 'light';
	const id = dark ? s.paletteDark : s.paletteLight;
	return findPalette(id, kind, extra) ?? findPalette(kind, kind, [])!;
}

const DENSITY: Record<Density, string> = { compact: '0.8', cozy: '1', comfortable: '1.2' };

/** All CSS custom properties for a palette and the user's settings. */
export function buildTokens(p: Palette, s: ThemeSettings): Tokens {
	const c = p.colors;
	const light = p.kind === 'light';
	const accent = s.accent && parseHex(s.accent) ? s.accent.toLowerCase() : c.accent;
	const bubbleOut = mix(accent, c.bg, light ? 0.85 : 0.72);
	const scale = Math.min(150, Math.max(80, Math.round(s.scale))) / 100;
	return {
		...c,
		accent,
		'accent-hover': mix(accent, light ? '#000000' : '#ffffff', 0.14),
		'accent-soft': mix(accent, c.bg, light ? 0.88 : 0.8),
		'accent-text': readableTextOn(accent),
		'focus-ring': accent,
		selection: withAlpha(accent, 0.35),
		'bubble-in-text': c.text,
		'bubble-out': bubbleOut,
		'bubble-out-text': c.text,
		'scrollbar-hover': mix(c.scrollbar, c.text, 0.25),
		overlay: light ? '#0f111473' : '#000000a6',
		shadow: light ? '#0f11141f' : '#00000066',
		density: DENSITY[s.density],
		scale: String(scale)
	};
}

/** Writes the tokens on `el` (normally `document.documentElement`). */
export function applyTokens(el: HTMLElement, tokens: Tokens, kind: 'light' | 'dark'): void {
	for (const name of TOKEN_NAMES) el.style.setProperty(`--${name}`, tokens[name]);
	el.dataset.theme = kind;
	el.style.colorScheme = kind;
}

export interface UserTheme {
	name: string;
	kind: 'light' | 'dark';
	colors: Partial<Record<PaletteColor, string>>;
}

export type Validation = { ok: true; theme: UserTheme } | { ok: false; error: string };

/** Validates an imported theme file (FR-T6). Unknown keys are rejected. */
export function validateUserTheme(input: unknown): Validation {
	if (typeof input !== 'object' || input === null) return { ok: false, error: 'not an object' };
	const t = input as Record<string, unknown>;
	if (typeof t.name !== 'string' || !t.name.trim())
		return { ok: false, error: 'name is required' };
	if (t.kind !== 'light' && t.kind !== 'dark')
		return { ok: false, error: 'kind must be light or dark' };
	if (typeof t.colors !== 'object' || t.colors === null)
		return { ok: false, error: 'colors are required' };
	const colors: Partial<Record<PaletteColor, string>> = {};
	for (const [key, value] of Object.entries(t.colors)) {
		if (!(PALETTE_COLORS as readonly string[]).includes(key))
			return { ok: false, error: `unknown color ${key}` };
		if (typeof value !== 'string' || !parseHex(value))
			return { ok: false, error: `${key} must be #rrggbb` };
		colors[key as PaletteColor] = value;
	}
	return { ok: true, theme: { name: t.name.trim(), kind: t.kind, colors } };
}

/** A user theme on top of the built-in base of the same kind. */
export function paletteFromUser(theme: UserTheme): Palette {
	const base = findPalette(theme.kind, theme.kind, [])!;
	return {
		id: `user:${theme.name}`,
		label: theme.name,
		kind: theme.kind,
		colors: { ...base.colors, ...theme.colors }
	};
}
