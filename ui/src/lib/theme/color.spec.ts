import { describe, expect, it } from 'vitest';
import { contrastRatio, mix, parseHex, readableTextOn, toHex } from './color.ts';

describe('color', () => {
	it('parses and formats hex colors', () => {
		expect(parseHex('#1b1d21')).toEqual({ r: 0x1b, g: 0x1d, b: 0x21, a: 1 });
		expect(parseHex('#FFFFFF80')).toEqual({ r: 255, g: 255, b: 255, a: 128 / 255 });
		expect(parseHex('red')).toBeNull();
		expect(parseHex('#12345')).toBeNull();
		expect(toHex({ r: 15, g: 157, b: 138, a: 1 })).toBe('#0f9d8a');
	});

	it('computes WCAG contrast ratios', () => {
		expect(contrastRatio('#000000', '#ffffff')).toBeCloseTo(21, 1);
		expect(contrastRatio('#ffffff', '#ffffff')).toBeCloseTo(1, 5);
		expect(contrastRatio('#767676', '#ffffff')).toBeCloseTo(4.54, 1);
	});

	it('picks the readable text color for a background', () => {
		expect(readableTextOn('#0b7a6b')).toBe('#ffffff');
		expect(readableTextOn('#ffd54f')).toBe('#111111');
	});

	it('mixes colors', () => {
		expect(mix('#000000', '#ffffff', 0.5)).toBe('#808080');
		expect(mix('#0f9d8a', '#ffffff', 0)).toBe('#0f9d8a');
		expect(mix('#0f9d8a', '#ffffff', 1)).toBe('#ffffff');
	});
});
