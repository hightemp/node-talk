import { describe, expect, it } from 'vitest';
import { SWIPE_MAX, SWIPE_REPLY, SwipeTracker } from './swipe.ts';

describe('swipe to reply (T-1106)', () => {
	it('follows a leftward drag and replies past the threshold', () => {
		const s = new SwipeTracker();
		s.start(200, 100);
		expect(s.move(195, 101)).toBe(0); // too small to decide
		expect(s.move(150, 102)).toBe(-50);
		expect(s.move(0, 102)).toBe(-SWIPE_MAX);
		expect(s.end()).toBe(true);
	});

	it('does nothing below the threshold or to the right', () => {
		const s = new SwipeTracker();
		s.start(200, 100);
		s.move(200 - SWIPE_REPLY + 10, 100);
		expect(s.end()).toBe(false);
		s.start(100, 100);
		expect(s.move(180, 100)).toBe(0);
		expect(s.end()).toBe(false);
	});

	it('gives way to vertical scrolling', () => {
		const s = new SwipeTracker();
		s.start(200, 100);
		expect(s.move(190, 140)).toBeNull();
		expect(s.move(100, 150)).toBeNull();
		expect(s.end()).toBe(false);
	});
});
