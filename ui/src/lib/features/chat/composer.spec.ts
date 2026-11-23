import { describe, expect, it } from 'vitest';
import { MAX_TEXT_CHARS, composerKey, lengthState, quoteReply, type SendKey } from './composer.ts';

const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({
	key: k,
	ctrlKey: false,
	metaKey: false,
	shiftKey: false,
	altKey: false,
	isComposing: false,
	...mods
});

describe('composerKey', () => {
	it('sends with Enter by default, Shift+Enter adds a line', () => {
		const mode: SendKey = 'enter';
		expect(composerKey(key('Enter'), mode, 'linux')).toBe('send');
		expect(composerKey(key('Enter', { shiftKey: true }), mode, 'linux')).toBe('newline');
		expect(composerKey(key('Enter', { ctrlKey: true }), mode, 'linux')).toBe('send');
		expect(composerKey(key('a'), mode, 'linux')).toBeNull();
	});

	it('sends with Ctrl/Cmd+Enter when configured', () => {
		const mode: SendKey = 'mod_enter';
		expect(composerKey(key('Enter'), mode, 'linux')).toBe('newline');
		expect(composerKey(key('Enter', { ctrlKey: true }), mode, 'linux')).toBe('send');
		expect(composerKey(key('Enter', { metaKey: true }), mode, 'macos')).toBe('send');
		expect(composerKey(key('Enter', { ctrlKey: true }), mode, 'macos')).toBe('newline');
	});

	it('never acts while an IME is composing', () => {
		expect(composerKey(key('Enter', { isComposing: true }), 'enter', 'linux')).toBeNull();
	});
});

describe('quoteReply', () => {
	it('prefixes a short quote for v1 peers', () => {
		expect(quoteReply('alice', 'Lunch at 1?\nOr 2?', 'Sure')).toBe(
			'> alice: Lunch at 1? Or 2?\nSure'
		);
		const long = 'x'.repeat(300);
		expect(quoteReply('bob', long, 'ok')).toBe(`> bob: ${'x'.repeat(117)}…\nok`);
	});
});

describe('lengthState', () => {
	it('shows a counter near the limit and blocks over it', () => {
		expect(lengthState('hi')).toEqual({
			show: false,
			over: false,
			remaining: MAX_TEXT_CHARS - 2
		});
		const near = 'a'.repeat(MAX_TEXT_CHARS - 100);
		expect(lengthState(near)).toMatchObject({ show: true, over: false, remaining: 100 });
		expect(lengthState(near + 'a'.repeat(101))).toMatchObject({
			show: true,
			over: true,
			remaining: -1
		});
		// Counts characters, not UTF-16 units: one emoji is one character.
		expect(lengthState('👍').remaining).toBe(MAX_TEXT_CHARS - 1);
	});
});
