import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { makePeer } from '#lib/ipc/mock.ts';
import { createMockSettingsApi } from '#lib/features/settings/api.ts';
import { SettingsStore } from '#lib/features/settings/store.svelte.ts';
import { ApiErrorException } from '#lib/ipc/index.ts';
import { createMockStorage, type MockStorage } from '#lib/features/files/storage.ts';
import { createMockSharesApi } from './api.ts';
import SharingSettings from './SharingSettings.svelte';

const alice = makePeer({ id: 'a', nickname: 'alice', trust: 'trusted' });
const bob = makePeer({ id: 'b', nickname: 'bob', trust: 'trusted' });

async function setup(
	opts: {
		seed?: Parameters<typeof createMockSharesApi>[0];
		desktop?: boolean;
		reject?: string;
		pick?: string | null | Error;
		storage?: MockStorage;
	} = {}
) {
	const settings = createMockSettingsApi();
	const store = new SettingsStore(settings);
	await store.load();
	const api = createMockSharesApi(opts.seed ?? [], { reject: opts.reject });
	const pickFolder = vi.fn(() =>
		opts.pick instanceof Error
			? Promise.reject(opts.pick)
			: Promise.resolve(opts.pick === undefined ? '/home/me/Photos' : opts.pick)
	);
	await render(SharingSettings, {
		store,
		api,
		peers: [alice, bob],
		pickFolder,
		desktop: opts.desktop ?? true,
		storage: opts.storage,
		show: () => true
	});
	return { settings, api, pickFolder };
}

describe('SharingSettings (T-1505)', () => {
	it('is off by default and the switch is saved', async () => {
		const { settings } = await setup();
		const toggle = page.getByRole('switch', { name: 'Share folders with trusted peers' });
		await expect.element(toggle).not.toBeChecked();
		await toggle.click();
		await expect.element(toggle).toBeChecked();
		expect(settings.values.get('share.enabled')).toBe('1');
		await expect.element(page.getByText('No shared folders yet')).toBeVisible();
	});

	it('shares a picked folder with chosen peers and rights', async () => {
		const { api } = await setup();
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await expect.element(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Photos');
		await expect.element(dialog.getByText('/home/me/Photos')).toBeVisible();
		await expect
			.element(dialog.getByRole('checkbox', { name: 'Deleted files go to the trash' }))
			.toBeChecked();

		await dialog.getByRole('checkbox', { name: 'Access for alice' }).click();
		// Granting access starts with looking and downloading.
		await expect.element(dialog.getByRole('checkbox', { name: 'See files' })).toBeChecked();
		await expect.element(dialog.getByRole('checkbox', { name: 'Download' })).toBeChecked();
		await dialog.getByRole('checkbox', { name: 'Upload' }).click();
		await dialog.getByRole('button', { name: 'Save' }).click();

		await vi.waitFor(() => expect(api.saved).toHaveLength(1));
		expect(api.saved[0]).toMatchObject({
			id: '',
			name: 'Photos',
			root: '/home/me/Photos',
			whole_computer: false,
			trash: true,
			peers: [{ peer_id: 'a', rights: ['list', 'download', 'upload'] }]
		});
		const list = page.getByRole('list', { name: 'Shared folders' });
		await expect.element(list.getByText('Photos')).toBeVisible();
		await expect.element(list.getByText('1 peer')).toBeVisible();
	});

	it('nothing happens when the folder picker is cancelled', async () => {
		const { api } = await setup({ pick: null });
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		expect(page.getByRole('dialog').query()).toBeNull();
		expect(api.saved).toHaveLength(0);
	});

	it('the whole computer needs a confirmation and is desktop only', async () => {
		const { api } = await setup();
		await page.getByRole('button', { name: 'Share the whole computer…' }).click();
		const warn = page.getByRole('dialog', { name: 'Share the whole computer?' });
		await expect.element(warn.getByText(/NodeTalk's own data stays hidden/)).toBeVisible();
		await warn.getByRole('button', { name: 'Share everything' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await expect
			.element(dialog.getByRole('textbox', { name: 'Name' }))
			.toHaveValue('Whole computer');
		await dialog.getByRole('button', { name: 'Save' }).click();
		await vi.waitFor(() => expect(api.saved).toHaveLength(1));
		expect(api.saved[0]).toMatchObject({ whole_computer: true, root: '' });
	});

	it('offers no whole computer on phones', async () => {
		await setup({ desktop: false });
		await expect.element(page.getByRole('button', { name: 'Share a folder…' })).toBeVisible();
		expect(page.getByRole('button', { name: 'Share the whole computer…' }).query()).toBeNull();
	});

	it('edits and stops sharing an existing folder', async () => {
		const { api } = await setup({
			seed: [
				{
					id: 's1',
					name: 'Docs',
					whole_computer: false,
					root: '/srv/docs',
					trash: true,
					created_at: 1,
					peers: [{ peer_id: 'b', rights: ['list'] }]
				}
			]
		});
		const list = page.getByRole('list', { name: 'Shared folders' });
		await expect.element(list.getByText('/srv/docs')).toBeVisible();
		await list.getByRole('button', { name: 'Edit Docs' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await expect
			.element(dialog.getByRole('checkbox', { name: 'Access for bob' }))
			.toBeChecked();
		await dialog.getByRole('checkbox', { name: 'Deleted files go to the trash' }).click();
		await dialog.getByRole('button', { name: 'Save' }).click();
		await vi.waitFor(() => expect(api.saved.at(-1)).toMatchObject({ id: 's1', trash: false }));

		await list.getByRole('button', { name: 'Stop sharing Docs' }).click();
		const confirm = page.getByRole('dialog', { name: 'Stop sharing Docs?' });
		await confirm.getByRole('button', { name: 'Stop sharing' }).click();
		await vi.waitFor(() => expect(api.removed).toEqual(['s1']));
		await expect.element(page.getByText('No shared folders yet')).toBeVisible();
	});

	it('counts only trusted peers and keeps the others on save (T-1605)', async () => {
		const { api } = await setup({
			seed: [
				{
					id: 's1',
					name: 'Docs',
					whole_computer: false,
					root: '/srv/docs',
					trash: true,
					created_at: 1,
					peers: [
						{ peer_id: 'a', rights: ['list'] },
						{ peer_id: 'gone', rights: ['list'] }
					]
				}
			]
		});
		const list = page.getByRole('list', { name: 'Shared folders' });
		await expect.element(list.getByText('1 peer')).toBeVisible();
		await list.getByRole('button', { name: 'Edit Docs' }).click();
		await page
			.getByRole('dialog', { name: 'Shared folder' })
			.getByRole('button', { name: 'Save' })
			.click();
		await vi.waitFor(() => expect(api.saved).toHaveLength(1));
		expect(api.saved[0].peers.map((p) => p.peer_id).sort()).toEqual(['a', 'gone']);
	});

	it('the editor opens again after Save and after Cancel', async () => {
		const { api } = await setup();
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await dialog.getByRole('button', { name: 'Save' }).click();
		await vi.waitFor(() => expect(api.saved).toHaveLength(1));
		await vi.waitFor(() => expect(dialog.query()).toBeNull());

		const list = page.getByRole('list', { name: 'Shared folders' });
		await list.getByRole('button', { name: 'Edit Photos' }).click();
		await expect.element(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Photos');
		await dialog.getByRole('button', { name: 'Cancel' }).click();
		await vi.waitFor(() => expect(dialog.query()).toBeNull());

		await list.getByRole('button', { name: 'Edit Photos' }).click();
		await expect.element(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Photos');
	});

	it('shows why the core refused a folder', async () => {
		await setup({ reject: "NodeTalk's own data cannot be shared" });
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await dialog.getByRole('button', { name: 'Save' }).click();
		await expect
			.element(dialog.getByRole('alert'))
			.toHaveTextContent("NodeTalk's own data cannot be shared");
	});

	it('on phones, deletes are permanent (T-1507)', async () => {
		const { api } = await setup({ desktop: false, pick: '/storage/emulated/0/DCIM' });
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		const dialog = page.getByRole('dialog', { name: 'Shared folder' });
		await expect.element(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('DCIM');
		expect(
			dialog.getByRole('checkbox', { name: 'Deleted files go to the trash' }).query()
		).toBeNull();
		await expect
			.element(dialog.getByText('This device has no trash: deleted files are gone for good.'))
			.toBeVisible();
		await dialog.getByRole('button', { name: 'Save' }).click();
		await vi.waitFor(() => expect(api.saved).toHaveLength(1));
		expect(api.saved[0]).toMatchObject({ root: '/storage/emulated/0/DCIM', trash: false });
	});

	it('asks for access to all files first on phones (T-1507)', async () => {
		const storage = createMockStorage(false);
		const { pickFolder } = await setup({ desktop: false, storage });
		await expect
			.element(page.getByText('To share folders, NodeTalk needs access to all files.'))
			.toBeVisible();
		await expect.element(page.getByRole('button', { name: 'Share a folder…' })).toBeDisabled();
		await page.getByRole('button', { name: 'Allow access…' }).click();
		expect(storage.requests).toBe(1);
		// The user comes back from system settings.
		storage.grant();
		window.dispatchEvent(new Event('focus'));
		await expect.element(page.getByRole('button', { name: 'Share a folder…' })).toBeEnabled();
		expect(page.getByRole('button', { name: 'Allow access…' }).query()).toBeNull();
		expect(pickFolder).not.toHaveBeenCalled();
	});

	it('says when a picked folder is not on the device (T-1507)', async () => {
		await setup({
			desktop: false,
			pick: new ApiErrorException({ kind: 'invalid_input', message: 'not on this device' })
		});
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent(
				'This folder is not on the device. Pick one in internal storage or on a memory card.'
			);
		expect(page.getByRole('dialog').query()).toBeNull();
	});
});
