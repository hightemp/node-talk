import { describe, expect, it, vi } from 'vitest';
import { InputMenuState, insertText } from './input-menu.svelte.ts';

function field(value: string, start: number, end: number) {
	const input = document.createElement('input');
	input.value = value;
	document.body.appendChild(input);
	input.setSelectionRange(start, end);
	return input;
}

describe('input menu', () => {
	it('copies, cuts and pastes through the clipboard', async () => {
		const clip = {
			text: '',
			readText: vi.fn(() => Promise.resolve(clip.text)),
			writeText: vi.fn((t: string) => {
				clip.text = t;
				return Promise.resolve();
			})
		};
		const input = field('hello world', 6, 11);
		const onInput = vi.fn();
		input.addEventListener('input', onInput);
		const m = new InputMenuState();
		m.show(input, 1, 2);
		expect(m.hasSelection).toBe(true);
		await m.copy(clip);
		expect(clip.text).toBe('world');
		await m.cut(clip);
		expect(input.value).toBe('hello ');
		expect(onInput).toHaveBeenCalled();
		input.setSelectionRange(0, 0);
		await m.paste(clip);
		expect(input.value).toBe('worldhello ');
		m.selectAll();
		expect(input.selectionEnd! - input.selectionStart!).toBe(input.value.length);
		input.remove();
	});

	it('never edits read-only fields', async () => {
		const clip = {
			readText: vi.fn(() => Promise.resolve('x')),
			writeText: vi.fn(() => Promise.resolve())
		};
		const input = field('fixed', 0, 5);
		input.readOnly = true;
		const m = new InputMenuState();
		m.show(input, 0, 0);
		await m.cut(clip);
		await m.paste(clip);
		expect(input.value).toBe('fixed');
		await m.copy(clip);
		expect(clip.writeText).toHaveBeenCalledWith('fixed');
		input.remove();
	});

	it('insertText replaces the selection', () => {
		const input = field('abcdef', 2, 4);
		insertText(input, 'XY');
		expect(input.value).toBe('abXYef');
		input.remove();
	});
});
