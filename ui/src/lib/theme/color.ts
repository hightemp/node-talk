// Small color toolkit for the theme engine (no dependencies).

export interface Rgba {
	r: number;
	g: number;
	b: number;
	/** 0..1 */
	a: number;
}

const HEX = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i;

export function parseHex(hex: string): Rgba | null {
	const m = HEX.exec(hex.trim());
	if (!m) return null;
	const n = parseInt(m[1], 16);
	return {
		r: (n >> 16) & 255,
		g: (n >> 8) & 255,
		b: n & 255,
		a: m[2] ? parseInt(m[2], 16) / 255 : 1
	};
}

const byte = (v: number) =>
	Math.round(Math.min(255, Math.max(0, v)))
		.toString(16)
		.padStart(2, '0');

export function toHex({ r, g, b, a }: Rgba): string {
	return `#${byte(r)}${byte(g)}${byte(b)}${a < 1 ? byte(a * 255) : ''}`;
}

function must(hex: string): Rgba {
	const c = parseHex(hex);
	if (!c) throw new Error(`invalid color ${hex}`);
	return c;
}

/** WCAG relative luminance (alpha ignored). */
export function luminance(hex: string): number {
	const { r, g, b } = must(hex);
	const lin = (v: number) => {
		const s = v / 255;
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	};
	return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** WCAG contrast ratio, 1..21. */
export function contrastRatio(a: string, b: string): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

const LIGHT_TEXT = '#ffffff';
const DARK_TEXT = '#111111';

/** White or near-black, whichever reads better on `bg`. */
export function readableTextOn(bg: string): string {
	return contrastRatio(LIGHT_TEXT, bg) >= contrastRatio(DARK_TEXT, bg) ? LIGHT_TEXT : DARK_TEXT;
}

/** Linear mix: `t = 0` gives `a`, `t = 1` gives `b` (opaque result). */
export function mix(a: string, b: string, t: number): string {
	const x = must(a);
	const y = must(b);
	const k = (p: number, q: number) => p + (q - p) * t;
	return toHex({ r: k(x.r, y.r), g: k(x.g, y.g), b: k(x.b, y.b), a: 1 });
}

/** Same color with a new alpha (0..1). */
export function withAlpha(hex: string, alpha: number): string {
	return toHex({ ...must(hex), a: alpha });
}
