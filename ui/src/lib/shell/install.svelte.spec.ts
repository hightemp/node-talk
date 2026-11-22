import { afterEach, describe, expect, it, vi } from 'vitest';
import { installLockdown } from './lockdown.ts';

describe('installLockdown', () => {
	let stop: (() => void) | undefined;
	afterEach(() => stop?.());

	function setup() {
		const hooks = { onZoom: vi.fn(), onOpenUrl: vi.fn(), onInputMenu: vi.fn() };
		stop = installLockdown(window, { platform: 'linux', dev: false, ...hooks });
		return hooks;
	}

	const fire = (target: EventTarget, event: Event) => {
		target.dispatchEvent(event);
		return event.defaultPrevented;
	};

	it('suppresses the WebView context menu and offers ours in inputs', () => {
		const hooks = setup();
		const div = document.body.appendChild(document.createElement('div'));
		expect(fire(div, new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))).toBe(
			true
		);
		const input = document.body.appendChild(document.createElement('input'));
		expect(
			fire(
				input,
				new MouseEvent('contextmenu', {
					bubbles: true,
					cancelable: true,
					clientX: 10,
					clientY: 20
				})
			)
		).toBe(true);
		expect(hooks.onInputMenu).toHaveBeenCalledWith(input, 10, 20);
		div.remove();
		input.remove();
	});

	it('blocks keys and ctrl+wheel zoom, routes zoom keys to the app', () => {
		const hooks = setup();
		expect(
			fire(
				document.body,
				new KeyboardEvent('keydown', { key: 'F5', bubbles: true, cancelable: true })
			)
		).toBe(true);
		expect(
			fire(
				document.body,
				new KeyboardEvent('keydown', {
					key: '=',
					ctrlKey: true,
					bubbles: true,
					cancelable: true
				})
			)
		).toBe(true);
		expect(hooks.onZoom).toHaveBeenCalledWith('zoom-in');
		expect(
			fire(
				document.body,
				new WheelEvent('wheel', {
					deltaY: -100,
					ctrlKey: true,
					bubbles: true,
					cancelable: true
				})
			)
		).toBe(true);
		expect(
			fire(
				document.body,
				new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true })
			)
		).toBe(false);
		expect(
			fire(
				document.body,
				new KeyboardEvent('keydown', { key: 'a', bubbles: true, cancelable: true })
			)
		).toBe(false);
	});

	it('opens links outside instead of navigating', () => {
		const hooks = setup();
		const a = document.body.appendChild(document.createElement('a'));
		a.href = 'https://example.org/page';
		a.textContent = 'link';
		expect(fire(a, new MouseEvent('click', { bubbles: true, cancelable: true }))).toBe(true);
		expect(hooks.onOpenUrl).toHaveBeenCalledWith('https://example.org/page');
		const inner = document.body.appendChild(document.createElement('a'));
		inner.href = '#section';
		expect(fire(inner, new MouseEvent('click', { bubbles: true, cancelable: true }))).toBe(
			false
		);
		a.remove();
		inner.remove();
	});

	it('dropped files never navigate the WebView', () => {
		setup();
		expect(
			fire(document.body, new DragEvent('dragover', { bubbles: true, cancelable: true }))
		).toBe(true);
		expect(
			fire(document.body, new DragEvent('drop', { bubbles: true, cancelable: true }))
		).toBe(true);
	});

	it('stop() removes every listener', () => {
		setup();
		stop!();
		stop = undefined;
		expect(
			fire(
				document.body,
				new KeyboardEvent('keydown', { key: 'F5', bubbles: true, cancelable: true })
			)
		).toBe(false);
	});
});
