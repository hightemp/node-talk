import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { tick } from 'svelte';
import Harness from './__fixtures__/VirtualHarness.svelte';
import ScrollArea from './ScrollArea.svelte';
import { createRawSnippet } from 'svelte';
import type { VirtualListApi } from './virtual.ts';

/** Exports of the harness (typed for the linter). */
interface HarnessApi {
	api(): VirtualListApi;
	prepend(n: number): void;
	append(n: number): void;
	grow(id: string, h: number): void;
}
const mount = async (props: Record<string, unknown>) => {
	const r = await render(Harness, props);
	return { container: r.container, component: r.component as unknown as HarnessApi };
};

const frames = async (n = 3) => {
	for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
	await tick();
};
const viewport = (c: HTMLElement) => c.querySelector<HTMLElement>('[aria-label="Messages"]')!;
const rows = (c: HTMLElement) =>
	[...c.querySelectorAll<HTMLElement>('[data-row]')].map((e) => e.dataset.row);
const visible = (c: HTMLElement) => {
	const vp = viewport(c).getBoundingClientRect();
	return [...c.querySelectorAll<HTMLElement>('[data-row]')]
		.filter((e) => {
			const r = e.getBoundingClientRect();
			return r.bottom > vp.top + 1 && r.top < vp.bottom - 1;
		})
		.map((e) => e.dataset.row);
};

describe('VirtualList', () => {
	it('renders 100k rows with only a window in the DOM (benchmark)', async () => {
		const t0 = performance.now();
		const { container } = await mount({ count: 100_000 });
		await frames();
		const ms = performance.now() - t0;
		expect(rows(container).length).toBeGreaterThan(0);
		expect(rows(container).length).toBeLessThan(60);
		expect(ms).toBeLessThan(1500);
		expect(visible(container)[0]).toBe('m0');
		await expect.element(page.getByRole('list', { name: 'Messages' })).toBeInTheDocument();
		const item = container.querySelector('[role="listitem"]')!;
		expect(item.getAttribute('aria-setsize')).toBe('100000');
		expect(item.getAttribute('aria-posinset')).toBe('1');
	});

	it('scrolls to an index and renders the rows there', async () => {
		const { container, component } = await mount({ count: 100_000 });
		await frames();
		component.api().scrollToIndex(50_000, 'start');
		await frames();
		expect(visible(container)[0]).toBe('m50000');
	});

	it('starts at the bottom and sticks there when rows are appended', async () => {
		const { container, component } = await mount({ count: 500, stick: true });
		await frames();
		expect(visible(container).at(-1)).toBe('m499');
		expect(component.api().atBottom()).toBe(true);
		component.append(3);
		await frames();
		expect(visible(container).at(-1)).toBe('m502');
	});

	it('does not jump when older rows are prepended or rows above resize', async () => {
		const { container, component } = await mount({ count: 500, stick: true });
		await frames();
		const vp = viewport(container);
		vp.scrollTop = vp.scrollTop - 2000;
		vp.dispatchEvent(new Event('scroll'));
		await frames();
		const before = visible(container)[0]!;
		const top = () =>
			container.querySelector(`[data-row="${before}"]`)!.getBoundingClientRect().top;
		const y = top();
		expect(component.api().atBottom()).toBe(false);
		component.prepend(200);
		await frames();
		expect(Math.abs(top() - y)).toBeLessThan(2);
		// A row above the viewport changes height (e.g. an image loaded).
		const above = rows(container)[0]!;
		component.grow(above, 200);
		await frames();
		expect(Math.abs(top() - y)).toBeLessThan(2);
		// Appending while scrolled up does not yank the reader down.
		component.append(5);
		await frames();
		expect(Math.abs(top() - y)).toBeLessThan(2);
	});

	it('asks for more history near the top, once per batch', async () => {
		const onreachstart = vi.fn();
		const { container, component } = await mount({
			count: 200,
			stick: true,
			onreachstart
		});
		await frames();
		expect(onreachstart).not.toHaveBeenCalled();
		const vp = viewport(container);
		vp.scrollTop = 0;
		vp.dispatchEvent(new Event('scroll'));
		vp.dispatchEvent(new Event('scroll'));
		await frames();
		expect(onreachstart).toHaveBeenCalledTimes(1);
		component.prepend(50);
		await frames();
		vp.scrollTop = 0;
		vp.dispatchEvent(new Event('scroll'));
		await frames();
		expect(onreachstart).toHaveBeenCalledTimes(2);
	});

	it('reports the rows on screen and the at-bottom state', async () => {
		const onvisible = vi.fn();
		const { container } = await mount({ count: 300, stick: true, onvisible });
		await frames();
		const last = onvisible.mock.lastCall![0] as {
			start: number;
			end: number;
			atBottom: boolean;
		};
		expect(last.end).toBe(300);
		expect(last.atBottom).toBe(true);
		expect(last.end - last.start).toBeLessThan(15);
		const vp = viewport(container);
		vp.scrollTop = 0;
		vp.dispatchEvent(new Event('scroll'));
		await frames();
		expect(onvisible.mock.lastCall![0]).toMatchObject({ start: 0, atBottom: false });
	});

	it('asks for more at the end in forward mode', async () => {
		const onreachend = vi.fn();
		const { container } = await mount({ count: 100, onreachend });
		await frames();
		const vp = viewport(container);
		vp.scrollTop = vp.scrollHeight;
		vp.dispatchEvent(new Event('scroll'));
		await frames();
		expect(onreachend).toHaveBeenCalledTimes(1);
	});
});

describe('ScrollArea', () => {
	it('shows edge shadows only where there is more to scroll', async () => {
		const children = createRawSnippet(() => ({
			render: () => '<div style="block-size: 1000px">long</div>'
		}));
		const { container } = await render(ScrollArea, {
			label: 'Area',
			style: 'block-size: 200px',
			children
		});
		const area = container.querySelector<HTMLElement>('[aria-label="Area"]')!;
		await frames();
		expect(area.dataset.start).toBeUndefined();
		expect(area.dataset.end).toBe('');
		area.scrollTop = 400;
		area.dispatchEvent(new Event('scroll'));
		await frames();
		expect(area.dataset.start).toBe('');
		expect(area.dataset.end).toBe('');
		area.scrollTop = 1000;
		area.dispatchEvent(new Event('scroll'));
		await frames();
		expect(area.dataset.end).toBeUndefined();
	});
});
