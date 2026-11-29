import { describe, expect, it } from 'vitest';
import { UpdatesStore } from './store.svelte.ts';
import {
	createMockUpdatesApi,
	defaultChannel,
	renderNotes,
	makeOffer,
	offerAction,
	releaseUrl
} from './updates.ts';

describe('update offers (T-1210)', () => {
	it('installs in place where possible, else links to the download', () => {
		const offer = makeOffer();
		expect(offerAction({ kind: 'self_update', download_page: '' }, offer)).toBe('install');
		expect(offerAction({ kind: 'android', download_page: '' }, offer)).toBe('install');
		expect(offerAction({ kind: 'link', download_page: '' }, offer)).toBe('download');
		expect(offerAction(null, offer)).toBe('download');
		expect(
			offerAction({ kind: 'self_update', download_page: '' }, makeOffer({ manual: true }))
		).toBe('download');
		expect(releaseUrl('v1.2.0')).toBe(
			'https://github.com/hightemp/node-talk/releases/tag/v1.2.0'
		);
	});

	it('loads, checks, skips and remembers preferences', async () => {
		const api = createMockUpdatesApi({ offer: makeOffer(), updatedFrom: '0.9.0' });
		const store = new UpdatesStore(api);
		await store.load();
		expect(store.offer).toBeNull();
		expect(store.updatedFrom).toBe('0.9.0');
		expect((await store.check())?.version).toBe('1.1.0');
		expect(store.status?.last_check).toBeGreaterThan(0);
		expect(store.action).toBe('install');
		await store.skip();
		expect(store.offer).toBeNull();
		expect(store.status?.skipped).toBe('1.1.0');
		await store.clearSkipped();
		expect(store.status?.skipped).toBeNull();
		await store.setMode('off');
		await store.setChannel('beta');
		expect(api.calls.setSetting).toEqual([
			['update.skipped', ''],
			['update.mode', 'off'],
			['update.channel', 'beta']
		]);
	});

	it('takes scheduled offers from core events; auto mode opens the dialog', async () => {
		const store = new UpdatesStore(createMockUpdatesApi());
		await store.load();
		store.handle({ kind: 'update_available', offer: makeOffer({ version: '1.2.0' }) });
		expect(store.offer?.version).toBe('1.2.0');
		expect(store.dialogOpen).toBe(false);
		await store.setMode('auto');
		store.handle({ kind: 'update_available', offer: makeOffer({ version: '1.3.0' }) });
		expect(store.dialogOpen).toBe(true);
		store.handle({ kind: 'typing', peer_id: 'p', active: true });
		expect(store.offer?.version).toBe('1.3.0');
	});
});

describe('defaultChannel', () => {
	it('puts pre-release builds on beta, releases on stable (like the core)', () => {
		expect(defaultChannel('1.0.0-alpha.2')).toBe('beta');
		expect(defaultChannel('1.2.0-rc.1')).toBe('beta');
		expect(defaultChannel('1.0.0')).toBe('stable');
		expect(defaultChannel('1.0.0+build.5')).toBe('stable');
	});
});

describe('renderNotes', () => {
	it('renders release notes: headings as bold lines, lists, emphasis, no raw HTML', () => {
		const html = renderNotes('### Fixed\n- **Paging** works\n- <img src=x onerror=alert(1)>');
		expect(html).toContain('<strong>Fixed</strong>');
		expect(html).toContain('<li><strong>Paging</strong> works</li>');
		expect(html).not.toContain('<img');
		expect(html).not.toContain('###');
	});
});
