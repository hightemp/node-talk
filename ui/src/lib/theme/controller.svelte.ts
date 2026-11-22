// Reactive theme state (T-703): settings + system preference -> tokens,
// applied to the document and persisted through the core settings.
import {
	DEFAULT_THEME,
	applyTokens,
	buildTokens,
	paletteFor,
	resolveDark,
	type Density,
	type Palette,
	type ThemeMode,
	type ThemeSettings
} from './theme.ts';
import { parseHex } from './color.ts';

/** Setting keys (stored as strings in the core `settings` table). */
export const THEME_KEYS = {
	mode: 'ui.theme_mode',
	paletteLight: 'ui.palette_light',
	paletteDark: 'ui.palette_dark',
	accent: 'ui.accent',
	density: 'ui.density',
	scale: 'ui.scale'
} as const satisfies Record<keyof ThemeSettings, string>;

const MODES: ThemeMode[] = ['system', 'light', 'dark'];
const DENSITIES: Density[] = ['compact', 'cozy', 'comfortable'];

export function settingsFromStored(get: (key: string) => string | null): ThemeSettings {
	const mode = get(THEME_KEYS.mode) as ThemeMode | null;
	const density = get(THEME_KEYS.density) as Density | null;
	const accent = get(THEME_KEYS.accent);
	const scale = Number(get(THEME_KEYS.scale));
	return {
		mode: mode && MODES.includes(mode) ? mode : DEFAULT_THEME.mode,
		paletteLight: get(THEME_KEYS.paletteLight) || DEFAULT_THEME.paletteLight,
		paletteDark: get(THEME_KEYS.paletteDark) || DEFAULT_THEME.paletteDark,
		accent: accent && parseHex(accent) ? accent : null,
		density: density && DENSITIES.includes(density) ? density : DEFAULT_THEME.density,
		scale: Number.isFinite(scale) && scale >= 80 && scale <= 150 ? scale : DEFAULT_THEME.scale
	};
}

interface MediaLike {
	matches: boolean;
	addEventListener(type: 'change', listener: (e: { matches: boolean }) => void): void;
	removeEventListener(type: 'change', listener: (e: { matches: boolean }) => void): void;
}

export interface ThemeDeps {
	persist: (key: string, value: string) => Promise<unknown>;
	windowBg: (hex: string) => Promise<unknown>;
	media: MediaLike;
}

export class ThemeController {
	settings = $state<ThemeSettings>(DEFAULT_THEME);
	systemDark = $state(false);
	userPalettes = $state<Palette[]>([]);

	dark = $derived(resolveDark(this.settings.mode, this.systemDark));
	palette = $derived(paletteFor(this.settings, this.dark, this.userPalettes));
	tokens = $derived(buildTokens(this.palette, this.settings));

	#deps: ThemeDeps;

	constructor(initial: ThemeSettings, deps: ThemeDeps) {
		this.settings = initial;
		this.#deps = deps;
		this.systemDark = deps.media.matches;
	}

	/** Applies tokens to `root` now and on every change; returns a stop function. */
	attach(root: HTMLElement): () => void {
		const onMedia = (e: { matches: boolean }) => (this.systemDark = e.matches);
		this.#deps.media.addEventListener('change', onMedia);
		const stopEffect = $effect.root(() => {
			$effect(() => {
				applyTokens(root, this.tokens, this.palette.kind);
				void this.#deps.windowBg(this.tokens.bg).catch(() => {});
			});
		});
		applyTokens(root, this.tokens, this.palette.kind);
		return () => {
			this.#deps.media.removeEventListener('change', onMedia);
			stopEffect();
		};
	}

	/** Changes settings and persists the keys that changed. */
	async update(patch: Partial<ThemeSettings>): Promise<void> {
		const next = { ...this.settings, ...patch };
		const changed = (Object.keys(THEME_KEYS) as (keyof ThemeSettings)[]).filter(
			(k) => next[k] !== this.settings[k]
		);
		this.settings = next;
		for (const k of changed) {
			const value = next[k];
			await this.#deps.persist(THEME_KEYS[k], value === null ? '' : String(value));
		}
	}
}
