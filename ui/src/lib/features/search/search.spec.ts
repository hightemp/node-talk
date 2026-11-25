import { describe, expect, it } from 'vitest';
import { matchRanges, searchTerms, snippet, stepIndex } from './search.ts';

describe('searchTerms', () => {
	it('splits into unique words like the core does', () => {
		expect(searchTerms('  Hello, hello world ')).toEqual(['hello', 'world']);
		expect(searchTerms('Привет мир')).toEqual(['привет', 'мир']);
	});
	it('falls back to the raw text without word characters', () => {
		expect(searchTerms(' :) ')).toEqual([':)']);
		expect(searchTerms('   ')).toEqual([]);
	});
});

describe('matchRanges', () => {
	it('matches word prefixes case-insensitively', () => {
		expect(matchRanges('Hello there, helloworld and shell', ['hello'])).toEqual([
			[0, 5],
			[13, 18]
		]);
		expect(matchRanges('ПРИВЕТ всем', ['привет'])).toEqual([[0, 6]]);
	});
	it('matches several terms and substrings for the fallback', () => {
		expect(matchRanges('foo bar', ['bar', 'foo'])).toEqual([
			[0, 3],
			[4, 7]
		]);
		expect(matchRanges('ok :) fine:)', [':)'])).toEqual([
			[3, 5],
			[10, 12]
		]);
		expect(matchRanges('anything', [])).toEqual([]);
	});
	it('escapes regex characters', () => {
		expect(matchRanges('a.b axb', ['a.b'])).toEqual([[0, 3]]);
	});
});

describe('snippet', () => {
	it('cuts around the first hit and marks hits', () => {
		const text = `${'x'.repeat(100)} needle ${'y'.repeat(100)}`;
		const parts = snippet(text, ['needle'], 10);
		expect(parts[0]).toEqual({ text: `…${'x'.repeat(9)} `, hit: false });
		expect(parts[1]).toEqual({ text: 'needle', hit: true });
		expect(parts[2]).toEqual({ text: ` ${'y'.repeat(9)}…`, hit: false });
	});
	it('keeps short text whole and collapses whitespace', () => {
		expect(snippet('a\n\nfoo  b', ['foo'])).toEqual([
			{ text: 'a ', hit: false },
			{ text: 'foo', hit: true },
			{ text: ' b', hit: false }
		]);
		expect(snippet('no hit', ['zzz'])).toEqual([{ text: 'no hit', hit: false }]);
	});
});

describe('stepIndex', () => {
	it('wraps around', () => {
		expect(stepIndex(0, 3, 1)).toBe(1);
		expect(stepIndex(2, 3, 1)).toBe(0);
		expect(stepIndex(0, 3, -1)).toBe(2);
		expect(stepIndex(-1, 0, 1)).toBe(-1);
	});
});
