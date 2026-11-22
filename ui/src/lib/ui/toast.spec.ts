import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastQueue } from './toast.svelte.ts';

describe('toasts', () => {
	beforeEach(() => vi.useFakeTimers());
	afterEach(() => vi.useRealTimers());

	it('pushes, auto-dismisses and dismisses manually', () => {
		const q = new ToastQueue();
		const id = q.push({ message: 'Copied' });
		q.push({ message: 'Error', kind: 'error', duration: 0 });
		expect(q.items.map((t) => t.message)).toEqual(['Copied', 'Error']);
		vi.advanceTimersByTime(4000);
		// Sticky toasts (duration 0) stay.
		expect(q.items.map((t) => t.message)).toEqual(['Error']);
		q.dismiss(q.items[0].id);
		expect(q.items).toEqual([]);
		q.dismiss(id); // no-op
	});

	it('keeps at most five, dropping the oldest', () => {
		const q = new ToastQueue();
		for (let i = 0; i < 7; i++) q.push({ message: String(i), duration: 0 });
		expect(q.items.map((t) => t.message)).toEqual(['2', '3', '4', '5', '6']);
	});
});
