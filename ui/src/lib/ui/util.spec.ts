import { describe, expect, it } from 'vitest';
import { contrastRatio } from '#lib/theme/color.ts';
import { AVATAR_COLORS, avatarColor, clampStep, formatShortcut, initials } from './util.ts';

describe('ui utils', () => {
	it('initials take up to two letters from words', () => {
		expect(initials('Alice Smith')).toBe('AS');
		expect(initials('bob')).toBe('B');
		expect(initials('  анна  мария ивановна ')).toBe('АМ');
		expect(initials('alice@laptop')).toBe('A');
		expect(initials('')).toBe('?');
		expect(initials('😀 Party')).toBe('😀P');
	});

	it('avatar colors are deterministic and readable with white text', () => {
		expect(avatarColor('peer-1')).toBe(avatarColor('peer-1'));
		const used = new Set(Array.from({ length: 50 }, (_, i) => avatarColor(`peer-${i}`)));
		expect(used.size).toBeGreaterThan(4);
		for (const c of AVATAR_COLORS)
			expect(contrastRatio('#ffffff', c), c).toBeGreaterThanOrEqual(4.5);
	});

	it('shortcuts render per platform', () => {
		expect(formatShortcut('Mod+K', 'macos')).toBe('⌘K');
		expect(formatShortcut('Mod+Shift+F', 'macos')).toBe('⇧⌘F');
		expect(formatShortcut('Mod+K', 'linux')).toBe('Ctrl+K');
		expect(formatShortcut('Alt+ArrowUp', 'windows')).toBe('Alt+↑');
		expect(formatShortcut('Mod+,', 'macos')).toBe('⌘,');
	});

	it('number input values are clamped and stepped', () => {
		expect(clampStep(5, 0, 10, 1)).toBe(5);
		expect(clampStep(-3, 0, 10, 1)).toBe(0);
		expect(clampStep(12, 0, 10, 1)).toBe(10);
		expect(clampStep(7, 0, 100, 5)).toBe(5);
		expect(clampStep(8, 0, 100, 5)).toBe(10);
		expect(clampStep(Number.NaN, 1, 10, 1)).toBe(1);
	});
});
