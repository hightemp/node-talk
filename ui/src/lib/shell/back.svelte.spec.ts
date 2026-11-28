import { afterEach, describe, expect, it, vi } from 'vitest';
import { handleBack, installBack } from './back.ts';
import { NavState } from './nav.svelte.ts';

describe('Android back (T-1106)', () => {
	afterEach(() => {
		document.body.innerHTML = '';
	});

	it('steps back through panel, chat and section, then lets the app go', () => {
		const nav = new NavState();
		nav.openChat('a');
		nav.panelOpen = true;
		expect(handleBack(nav)).toBe(true);
		expect(nav.panelOpen).toBe(false);
		expect(handleBack(nav)).toBe(true);
		expect(nav.peerId).toBeNull();
		nav.go('settings');
		expect(handleBack(nav)).toBe(true);
		expect(nav.section).toBe('chats');
		expect(handleBack(nav)).toBe(false);
	});

	it('closes an open dialog first with Escape', () => {
		const nav = { back: vi.fn(() => true) };
		document.body.innerHTML = '<div role="dialog" data-state="open"><button>x</button></div>';
		const keys: string[] = [];
		document.addEventListener('keydown', (e) => keys.push(e.key), { once: true });
		expect(handleBack(nav)).toBe(true);
		expect(keys).toEqual(['Escape']);
		expect(nav.back).not.toHaveBeenCalled();
	});

	it('is reachable from the native side while installed', () => {
		const off = installBack({ back: () => false });
		expect(window.nodetalkBack?.()).toBe(false);
		off();
		expect(window.nodetalkBack).toBeUndefined();
	});
});
