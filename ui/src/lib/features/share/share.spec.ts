import { describe, expect, it } from 'vitest';
import { createMockBackend, makePeer } from '#lib/ipc/mock.ts';
import { createStores } from '#lib/stores/index.svelte.ts';
import type { IncomingShare } from '#lib/ipc/backend.ts';
import { shareTargets } from './share.ts';

describe('share targets (T-1105)', () => {
	it('offers trusted, usable peers, online first', () => {
		const peers = [
			makePeer({ id: 'off', nickname: 'off', online: false }),
			makePeer({ id: 'on', nickname: 'on', online: true }),
			makePeer({ id: 'new', nickname: 'new', online: true, trust: 'unknown' }),
			makePeer({ id: 'old', nickname: 'old', online: true, outdated: true }),
			makePeer({ id: 'bad', nickname: 'bad', online: true, trust: 'blocked' })
		];
		expect(shareTargets(peers, '').map((p) => p.id)).toEqual(['on', 'off']);
	});

	it('filters by name', () => {
		const peers = [
			makePeer({ id: 'a', nickname: 'alice@laptop', display_name: 'Alice' }),
			makePeer({ id: 'b', nickname: 'bob' })
		];
		expect(shareTargets(peers, ' ALI').map((p) => p.id)).toEqual(['a']);
		expect(shareTargets(peers, 'laptop').map((p) => p.id)).toEqual(['a']);
	});
});

describe('share inbox (T-1105)', () => {
	async function setup(share: IncomingShare | undefined) {
		const backend = createMockBackend({
			peers: [makePeer({ id: 'a', nickname: 'alice' })],
			share
		});
		const stores = createStores(backend);
		await stores.start();
		return { backend, stores };
	}

	it('takes a share that launched the app', async () => {
		const { stores } = await setup({ text: 'look', uris: ['content://m/1/photo.jpg'] });
		expect(stores.share.pending?.text).toBe('look');
		expect(stores.share.pending?.files.map((f) => f.name)).toEqual(['photo.jpg']);
	});

	it('takes later shares when told, and ignores empty ones', async () => {
		const { backend, stores } = await setup(undefined);
		expect(stores.share.pending).toBeNull();
		backend.share({ text: '  ', uris: [] });
		await Promise.resolve();
		await Promise.resolve();
		expect(stores.share.pending).toBeNull();
		backend.share({ text: 'https://x.org', uris: [] });
		await vi_wait(() => stores.share.pending !== null);
		expect(stores.share.pending).toEqual({ text: 'https://x.org', files: [], missing: 0 });
	});

	it('counts shared documents that could not be read', async () => {
		// The mock treats paths ending in "/" as unreadable.
		const { stores } = await setup({ text: null, uris: ['content://m/gone/'] });
		expect(stores.share.pending).toEqual({ text: '', files: [], missing: 1 });
	});

	it('sends the files, then the text, and clears', async () => {
		const { stores } = await setup({ text: null, uris: ['content://m/1/a.pdf'] });
		await stores.chats.open('a');
		await stores.share.send('a', ' see this ');
		const out = stores.transfers.list.filter((t) => t.direction === 'outgoing');
		expect(out.map((t) => t.local_path)).toEqual(['content://m/1/a.pdf']);
		expect(stores.chats.messages('a').at(-1)?.body).toBe('see this');
		expect(stores.share.pending).toBeNull();
		stores.share.pending = { text: 'x', files: [], missing: 0 };
		stores.share.dismiss();
		expect(stores.share.pending).toBeNull();
	});
});

async function vi_wait(cond: () => boolean): Promise<void> {
	for (let i = 0; i < 20 && !cond(); i++) await new Promise((r) => setTimeout(r, 0));
	expect(cond()).toBe(true);
}
