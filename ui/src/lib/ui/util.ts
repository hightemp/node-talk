// Pure helpers behind the UI kit (unit-tested).

/** Background colors for avatars; all readable with white initials (AA). */
export const AVATAR_COLORS = [
	'#c2185b',
	'#7b1fa2',
	'#3949ab',
	'#0b6bb0',
	'#00796b',
	'#2e7d32',
	'#9a4a07',
	'#5d4037',
	'#455a64'
];

/** FNV-1a 32-bit hash. */
function hash(s: string): number {
	let h = 0x811c9dc5;
	for (let i = 0; i < s.length; i++) {
		h ^= s.charCodeAt(i);
		h = Math.imul(h, 0x01000193);
	}
	return h >>> 0;
}

/** Stable avatar color for a peer id (FR-U8). */
export function avatarColor(id: string): string {
	return AVATAR_COLORS[hash(id) % AVATAR_COLORS.length];
}

const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const firstGrapheme = (s: string) =>
	segmenter.segment(s)[Symbol.iterator]().next().value?.segment ?? '';

/** Up to two initials from the first two words. */
export function initials(name: string): string {
	const words = name.trim().split(/\s+/).filter(Boolean);
	if (!words.length) return '?';
	return words
		.slice(0, 2)
		.map((w) => firstGrapheme(w).toLocaleUpperCase())
		.join('');
}

export type Platform = 'macos' | 'windows' | 'linux' | 'android' | 'ios';

const MAC_MODIFIERS: Record<string, string> = { Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Mod: '⌘' };
const MAC_ORDER = ['Ctrl', 'Alt', 'Shift', 'Mod'];
const KEY_NAMES: Record<string, string> = {
	ArrowUp: '↑',
	ArrowDown: '↓',
	ArrowLeft: '←',
	ArrowRight: '→',
	Enter: '↵',
	Escape: 'Esc'
};

/** `Mod+Shift+F` -> `⇧⌘F` on macOS, `Ctrl+Shift+F` elsewhere. */
export function formatShortcut(spec: string, platform: Platform): string {
	const parts = spec.split('+');
	const key = parts.pop() ?? '';
	const keyName = KEY_NAMES[key] ?? (key.length === 1 ? key.toUpperCase() : key);
	if (platform === 'macos' || platform === 'ios') {
		const mods = MAC_ORDER.filter((m) => parts.includes(m)).map((m) => MAC_MODIFIERS[m]);
		return mods.join('') + keyName;
	}
	return [...parts.map((m) => (m === 'Mod' ? 'Ctrl' : m)), keyName].join('+');
}

/** Platform of the running WebView. */
export function detectPlatform(
	ua: string = typeof navigator === 'undefined' ? '' : navigator.userAgent
): Platform {
	if (/Android/i.test(ua)) return 'android';
	if (/iPhone|iPad/i.test(ua)) return 'ios';
	if (/Mac OS X|Macintosh/i.test(ua)) return 'macos';
	if (/Windows/i.test(ua)) return 'windows';
	return 'linux';
}

/** Clamps to [min, max] and snaps to the nearest step from `min`. */
export function clampStep(value: number, min: number, max: number, step: number): number {
	if (!Number.isFinite(value)) return min;
	const snapped = min + Math.round((value - min) / step) * step;
	return Math.min(max, Math.max(min, snapped));
}
