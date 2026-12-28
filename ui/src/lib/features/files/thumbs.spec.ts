import { describe, expect, it } from 'vitest';
import { ThumbLoader } from './thumbs.ts';

/** A fetch that resolves when the test says so. */
function deferred() {
	const calls: { key: string; resolve: (v: string | null) => void }[] = [];
	const fetch = (key: string) => () =>
		new Promise<string | null>((resolve) => calls.push({ key, resolve }));
	return { calls, fetch };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('ThumbLoader (T-1509)', () => {
	it('asks at most four at a time and caches the answers', async () => {
		const d = deferred();
		const l = new ThumbLoader(4);
		const got = ['a', 'b', 'c', 'd', 'e', 'f'].map((k) => l.request(k, d.fetch(k)));
		await tick();
		expect(d.calls.map((c) => c.key)).toEqual(['a', 'b', 'c', 'd']);
		d.calls[0].resolve('data:a');
		await tick();
		expect(d.calls.map((c) => c.key)).toEqual(['a', 'b', 'c', 'd', 'e']);
		for (const c of d.calls.slice(1)) c.resolve(`data:${c.key}`);
		await tick();
		d.calls[5].resolve(null);
		expect(await Promise.all(got)).toEqual([
			'data:a',
			'data:b',
			'data:c',
			'data:d',
			'data:e',
			null
		]);
		expect(l.get('a')).toBe('data:a');
		expect(l.get('f')).toBeNull();
		expect(l.get('zzz')).toBeUndefined();
	});

	it('asks once per key and forgets queued ones that scrolled away', async () => {
		const d = deferred();
		const l = new ThumbLoader(1);
		const first = l.request('a', d.fetch('a'));
		const again = l.request('a', d.fetch('a'));
		void l.request('b', d.fetch('b'));
		void l.request('c', d.fetch('c'));
		l.cancel('b');
		await tick();
		expect(d.calls.map((c) => c.key)).toEqual(['a']);
		d.calls[0].resolve('data:a');
		expect(await first).toBe('data:a');
		expect(await again).toBe('data:a');
		await tick();
		expect(d.calls.map((c) => c.key)).toEqual(['a', 'c']);
		expect(l.get('b')).toBeUndefined();
	});

	it('a failed fetch counts as no thumbnail', async () => {
		const l = new ThumbLoader(2);
		expect(await l.request('x', () => Promise.reject(new Error('gone')))).toBeNull();
		expect(l.get('x')).toBeNull();
	});

	it('clear drops the cache and the queue', async () => {
		const d = deferred();
		const l = new ThumbLoader(1);
		void l.request('a', d.fetch('a'));
		void l.request('b', d.fetch('b'));
		l.clear();
		d.calls[0].resolve('data:a');
		await tick();
		expect(l.get('a')).toBeUndefined();
		expect(d.calls.map((c) => c.key)).toEqual(['a']);
	});
});
