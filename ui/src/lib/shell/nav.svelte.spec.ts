import { describe, expect, it } from 'vitest';
import { NavState } from './nav.svelte.ts';

describe('navigation', () => {
	it('switches sections and remembers the open chat', () => {
		const nav = new NavState();
		expect(nav.section).toBe('chats');
		nav.openChat('alice');
		expect(nav.peerId).toBe('alice');
		nav.go('settings');
		expect(nav.section).toBe('settings');
		nav.go('chats');
		expect(nav.peerId).toBe('alice');
	});

	it('carries a message to focus when opening a chat (T-811)', () => {
		const nav = new NavState();
		nav.openChat('alice', 'm1');
		const first = nav.focus;
		expect(first).toEqual({ peerId: 'alice', msgId: 'm1' });
		nav.openChat('alice', 'm1');
		expect(nav.focus).not.toBe(first);
		nav.openChat('bob');
		expect(nav.focus).toBeNull();
	});

	it('back closes the chat first, then returns to chats', () => {
		const nav = new NavState();
		nav.openChat('bob');
		expect(nav.back()).toBe(true);
		expect(nav.peerId).toBeNull();
		nav.go('events');
		expect(nav.back()).toBe(true);
		expect(nav.section).toBe('chats');
		expect(nav.back()).toBe(false);
	});
});
