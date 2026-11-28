import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { makeMessage } from '#lib/ipc/mock.ts';
import MessageBubble from './MessageBubble.svelte';

function drag(el: Element, from: number, to: number, pointerType = 'touch'): void {
	const ev = (type: string, x: number) =>
		new PointerEvent(type, { bubbles: true, pointerType, clientX: x, clientY: 50 });
	el.dispatchEvent(ev('pointerdown', from));
	for (let x = from; x >= to; x -= 10) el.dispatchEvent(ev('pointermove', x));
	el.dispatchEvent(ev('pointerup', to));
}

describe('swipe to reply (T-1106)', () => {
	it('answers a message swiped left with a finger, not with a mouse', async () => {
		const onswipe = vi.fn();
		const { container } = await render(MessageBubble, {
			message: makeMessage({ id: 'm', peer_id: 'a', body: 'hello', direction: 'incoming' }),
			first: true,
			last: true,
			style: 'bubbles',
			author: 'Alice',
			menu: [],
			onswipe
		});
		const msg = container.querySelector('[data-msg-id="m"]')!;
		drag(msg, 300, 280);
		expect(onswipe).not.toHaveBeenCalled();
		drag(msg, 300, 200, 'mouse');
		expect(onswipe).not.toHaveBeenCalled();
		drag(msg, 300, 200);
		expect(onswipe).toHaveBeenCalledOnce();
	});
});
