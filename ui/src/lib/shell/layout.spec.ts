import { describe, expect, it } from 'vitest';
import { clampWidth, layoutMode, LIST_WIDTH, stretchContent } from './layout.ts';

describe('shell layout', () => {
	it('maps window width to a layout mode', () => {
		expect(layoutMode(1400)).toBe('wide');
		expect(layoutMode(1100)).toBe('wide');
		expect(layoutMode(1099)).toBe('medium');
		expect(layoutMode(720)).toBe('medium');
		expect(layoutMode(719)).toBe('narrow');
		expect(layoutMode(360)).toBe('narrow');
	});

	it('clamps panel widths and survives garbage', () => {
		expect(clampWidth(300, LIST_WIDTH)).toBe(300);
		expect(clampWidth(50, LIST_WIDTH)).toBe(LIST_WIDTH.min);
		expect(clampWidth(5000, LIST_WIDTH)).toBe(LIST_WIDTH.max);
		expect(clampWidth(Number.NaN, LIST_WIDTH)).toBe(LIST_WIDTH.initial);
	});
});

describe('stretchContent (T-1613)', () => {
	it('stretches an open chat and other sections, not the empty state', () => {
		expect(stretchContent('chats', true)).toBe(true);
		expect(stretchContent('chats', false)).toBe(false);
		expect(stretchContent('files', false)).toBe(true);
	});
});
