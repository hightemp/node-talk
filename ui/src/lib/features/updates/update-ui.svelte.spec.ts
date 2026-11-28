import { describe, expect, it } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { UpdatesStore } from './store.svelte.ts';
import { createMockUpdatesApi, makeOffer } from './updates.ts';
import UpdateDialog from './UpdateDialog.svelte';
import UpdateSettings from './UpdateSettings.svelte';
import WhatsNew from './WhatsNew.svelte';

async function store(opts: Parameters<typeof createMockUpdatesApi>[0] = {}) {
	const api = createMockUpdatesApi({ offer: makeOffer(), ...opts });
	const s = new UpdatesStore(api);
	await s.load();
	await s.check();
	s.dialogOpen = true;
	return { api, s };
}

describe('update dialog (T-1210)', () => {
	it('shows the notes and installs', async () => {
		const { api, s } = await store();
		await render(UpdateDialog, { updates: s });
		await expect
			.element(page.getByRole('heading', { name: 'NodeTalk 1.1.0 is available' }))
			.toBeVisible();
		await expect.element(page.getByText(/Faster transfers/)).toBeVisible();
		await page.getByRole('button', { name: 'Install and restart' }).click();
		await expect
			.element(page.getByText('Installing the update… NodeTalk restarts.'))
			.toBeVisible();
		expect(api.calls.install).toEqual([[false]]);
	});

	it('waits for transfers and offers to install on quit', async () => {
		const { api, s } = await store({
			outcome: { started: false, blocked: 'transfers_active' }
		});
		await render(UpdateDialog, { updates: s });
		await page.getByRole('button', { name: 'Install and restart' }).click();
		await expect.element(page.getByText(/Files are being sent or received/)).toBeVisible();
		await page.getByRole('button', { name: 'Install on quit' }).click();
		expect(api.calls.install).toEqual([[false], [true]]);
	});

	it('links to the download where the package manager updates', async () => {
		const { api, s } = await store({ info: { kind: 'link' } });
		await render(UpdateDialog, { updates: s });
		await expect.element(page.getByText(/updated by its package manager/)).toBeVisible();
		await page.getByRole('button', { name: 'Download' }).click();
		expect(api.calls.openUrl?.[0]?.[0]).toContain('/releases');
	});

	it('skips a version', async () => {
		const { api, s } = await store({ offer: makeOffer({ critical: true }) });
		await render(UpdateDialog, { updates: s });
		await expect.element(page.getByText(/Important update/)).toBeVisible();
		await page.getByRole('button', { name: 'Skip this version' }).click();
		expect(api.calls.skip).toEqual([['1.1.0']]);
		expect(s.offer).toBeNull();
	});
});

describe('Settings → Updates (T-1210)', () => {
	it('checks now, changes mode and channel, installs from a file', async () => {
		const api = createMockUpdatesApi();
		const s = new UpdatesStore(api);
		await s.load();
		await render(UpdateSettings, {
			updates: s,
			show: () => true,
			pickPackage: () => Promise.resolve('/tmp/NodeTalk.ntupdate')
		});
		await expect.element(page.getByText(/last checked: never/)).toBeVisible();
		await page.getByRole('button', { name: 'Check now' }).click();
		await expect.element(page.getByText('You have the latest version.')).toBeVisible();
		await page.getByRole('radio', { name: "Don't check (offline networks)" }).click();
		await page.getByRole('radio', { name: 'Beta' }).click();
		expect(api.calls.setSetting).toEqual([
			['update.mode', 'off'],
			['update.channel', 'beta']
		]);
		await page.getByRole('button', { name: 'Install update from file…' }).click();
		await expect
			.element(page.getByText('Installing the update… NodeTalk restarts.'))
			.toBeVisible();
		expect(api.calls.installFile).toEqual([['/tmp/NodeTalk.ntupdate']]);
	});

	it('says when this build has no updates', async () => {
		const s = new UpdatesStore(createMockUpdatesApi({ status: { available: false } }));
		await s.load();
		await render(UpdateSettings, { updates: s, show: () => true });
		await expect
			.element(page.getByText('Updates are not available in this build.'))
			.toBeVisible();
	});

	it('shows "What\'s new" once after an update', async () => {
		const s = new UpdatesStore(createMockUpdatesApi({ updatedFrom: '0.9.0' }));
		await s.load();
		await render(WhatsNew, { updates: s });
		await expect
			.element(page.getByText('NodeTalk was updated from 0.9.0 to 1.0.0.'))
			.toBeVisible();
		await page.getByRole('button', { name: 'Close', exact: true }).first().click();
		expect(s.updatedFrom).toBeNull();
	});
});
