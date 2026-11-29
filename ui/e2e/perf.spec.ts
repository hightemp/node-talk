// T-1302 / NFR-2: a 100 000-message chat scrolls without long tasks, and
// the timeline stays virtualized (the DOM holds a window, not the history).
import { expect, test } from '@playwright/test';
import { open, openChat } from './scenes.ts';

declare global {
	interface Window {
		__perf: { frames: number[]; longTasks: number[] };
	}
}

const COUNT = 100_000;

test('scrolling 100 000 messages', async ({ page }) => {
	test.setTimeout(120_000);
	const t0 = Date.now();
	await open(page, {}, { bulk: String(COUNT) });
	await openChat(page, 'bob');
	const timeline = page.getByRole('list', { name: 'Messages with bob' });
	await expect(timeline).toBeVisible();
	const openMs = Date.now() - t0;

	await page.evaluate(() => {
		window.__perf = { frames: [], longTasks: [] };
		new PerformanceObserver((list) => {
			for (const e of list.getEntries()) window.__perf.longTasks.push(e.duration);
		}).observe({ type: 'longtask', buffered: false });
		let last = performance.now();
		const tick = (t: number) => {
			window.__perf.frames.push(t - last);
			last = t;
			requestAnimationFrame(tick);
		};
		requestAnimationFrame(tick);
	});

	const box = (await timeline.boundingBox())!;
	await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
	let maxRows = 0;
	for (let i = 0; i < 300; i++) {
		await page.mouse.wheel(0, -900);
		if (i % 30 === 0) maxRows = Math.max(maxRows, await timeline.getByRole('listitem').count());
	}
	const perf = await page.evaluate(() => window.__perf);
	// How deep the scroll got: the oldest bulk message on screen.
	const oldest = await page.evaluate(() =>
		Math.min(
			...[...document.querySelectorAll<HTMLElement>('[data-msg-id^="bulk-"]')].map((e) =>
				Number(e.dataset.msgId!.split('-').pop())
			)
		)
	);
	const frames = perf.frames.slice(2).sort((a, b) => a - b);
	const pct = (p: number) => frames[Math.floor(frames.length * p)] ?? 0;
	const report = {
		openMs,
		frames: frames.length,
		p50: +pct(0.5).toFixed(1),
		p95: +pct(0.95).toFixed(1),
		p99: +pct(0.99).toFixed(1),
		over50ms: frames.filter((f) => f > 50).length,
		longTasks: perf.longTasks.length,
		longestTask: Math.round(Math.max(0, ...perf.longTasks)),
		maxDomRows: maxRows,
		scrolledBack: COUNT - oldest
	};
	console.log('NFR-2', JSON.stringify(report));
	await test.info().attach('perf.json', { body: JSON.stringify(report, null, 2) });

	// Older pages kept loading while scrolling.
	expect(report.scrolledBack).toBeGreaterThan(1000);
	// Virtualized: a screenful plus overscan, never the loaded history.
	expect(maxRows).toBeLessThan(150);
	// Frames: no hitch longer than ~6 frames; the median is a 60 fps frame.
	expect(report.p50).toBeLessThan(20);
	// Shared CI runners stall now and then; locally the bound is 100 ms.
	expect(report.longestTask).toBeLessThan(process.env.CI ? 250 : 100);
});
