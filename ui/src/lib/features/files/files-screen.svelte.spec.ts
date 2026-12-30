import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { makePeer } from '#lib/ipc/mock.ts';
import { createMockFilesApi, type MockFilesApi } from './api.ts';
import { createMockStorage } from './storage.ts';
import FilesScreen from './FilesScreen.svelte';
import type { PaneMemory } from './pane.svelte.ts';

const pat = makePeer({
	id: 'p',
	nickname: 'pat',
	trust: 'trusted',
	online: true,
	connected: true,
	encrypted: true,
	shared_caps: ['share']
});

let api: MockFilesApi;
let watch: ReturnType<typeof vi.fn<(ids: string[]) => Promise<boolean>>>;
let watchLocal: ReturnType<typeof vi.fn<(id: string) => Promise<boolean>>>;

async function setup(
	rights = ['list', 'download', 'upload', 'rename', 'delete'],
	memory?: PaneMemory
) {
	api = createMockFilesApi(
		{
			home: {
				me: {
					Docs: { 'note.txt': 'hello' },
					'a.txt': 'aaa',
					'b.txt': 'bbb',
					'cat.png': 'png'
				}
			}
		},
		[
			{
				id: 'p',
				shares: [
					{
						id: 's',
						name: 'Team',
						rights,
						files: { 'a.txt': 'theirs', Old: {}, 'dog.jpg': 'jpg' }
					}
				]
			}
		]
	);
	watch = vi.fn<(ids: string[]) => Promise<boolean>>(() => Promise.resolve(true));
	watchLocal = vi.fn<(id: string) => Promise<boolean>>(() => Promise.resolve(true));
	return render(FilesScreen, { api, peers: [pat], watch, watchLocal, memory });
}

const left = () => page.getByRole('region', { name: 'Left pane' });
const right = () => page.getByRole('region', { name: 'Right pane' });
const row = (pane: ReturnType<typeof left>, name: string) =>
	pane.getByRole('option', { name: new RegExp(`^${name}\\b`) });

async function openPeer(pane: ReturnType<typeof left>) {
	await pane.getByRole('combobox', { name: 'Location' }).selectOptions('pat');
	await row(pane, 'Team').dblClick();
	await expect.element(row(pane, 'Old')).toBeVisible();
}

describe('FilesScreen (T-1506)', () => {
	beforeEach(async () => {
		await page.viewport(1200, 800);
	});

	it('starts in the home folder and opens folders', async () => {
		await setup();
		const l = left();
		await expect.element(row(l, 'Docs')).toBeVisible();
		await expect.element(row(l, 'a.txt')).toBeVisible();
		await row(l, 'Docs').dblClick();
		await expect.element(row(l, 'note.txt')).toBeVisible();
		await l.getByRole('button', { name: 'me' }).click();
		await expect.element(row(l, 'a.txt')).toBeVisible();
	});

	it("browses a peer's shares", async () => {
		await setup();
		await openPeer(right());
		await expect.element(row(right(), 'a.txt')).toBeVisible();
		await expect
			.element(right().getByRole('navigation', { name: 'Right pane path' }))
			.toHaveTextContent('pat› Team');
	});

	it('uploads the selected file to the other pane', async () => {
		await setup();
		await openPeer(right());
		await row(left(), 'b.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('upload b.txt fail'));
		await expect.element(row(right(), 'b.txt')).toBeVisible();
	});

	it('asks what to do when the name is taken', async () => {
		await setup();
		await openPeer(right());
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		const ask = page.getByRole('dialog', { name: 'a.txt already exists' });
		await ask.getByRole('button', { name: 'Keep both' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('upload a.txt keep_both'));

		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await page
			.getByRole('dialog', { name: 'a.txt already exists' })
			.getByRole('button', { name: 'Skip' })
			.click();
		expect(api.calls.filter((c) => c.startsWith('upload a.txt'))).toHaveLength(1);
	});

	it('moves a file from a share by downloading, then deleting the source', async () => {
		await setup();
		await openPeer(left());
		// Right pane: this device.
		await row(left(), 'a.txt').click();
		await right().getByRole('combobox', { name: 'Location' }).selectOptions('Home');
		await expect.element(row(right(), 'Docs')).toBeVisible();
		await row(right(), 'Docs').dblClick();
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Move to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('remove a.txt'));
		expect(api.calls).toContain('download a.txt fail');
		expect(watch).toHaveBeenCalledTimes(1);
		await expect.element(row(right(), 'a.txt')).toBeVisible();
	});

	it('names the item when a peer refuses a rename (T-1612)', async () => {
		await setup();
		await openPeer(left());
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Rename' }).click();
		const dialog = page.getByRole('dialog', { name: 'Rename' });
		await dialog.getByRole('textbox').fill('Old');
		await dialog.getByRole('button', { name: 'Rename' }).click();
		await expect.element(dialog.getByText('Old already exists there')).toBeVisible();
	});

	it('opens the panes where they were when the section comes back (T-1614)', async () => {
		const memory: PaneMemory = [];
		const first = await setup(undefined, memory);
		await row(right(), 'Docs').dblClick();
		await expect.element(row(right(), 'note.txt')).toBeVisible();
		await first.unmount();
		await render(FilesScreen, { api, peers: [pat], watch, watchLocal, memory });
		await expect.element(row(right(), 'note.txt')).toBeVisible();
	});

	it('says when a copy from a share fails (T-1602)', async () => {
		await setup();
		watch.mockResolvedValue(false);
		await openPeer(left());
		await row(right(), 'Docs').dblClick();
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('download a.txt fail'));
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent('a.txt was not copied. See Transfers.');
	});

	it('keeps the source when the copy fails', async () => {
		await setup();
		watch.mockResolvedValue(false);
		await openPeer(left());
		await row(right(), 'Docs').dblClick();
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Move to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('download a.txt fail'));
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent('a.txt did not arrive completely, so the original was kept.');
		expect(api.calls).not.toContain('remove a.txt');
	});

	it('creates, renames and deletes in the active pane', async () => {
		await setup();
		const l = left();
		await row(l, 'a.txt').click();

		await page.getByRole('button', { name: 'New folder' }).click();
		let dialog = page.getByRole('dialog', { name: 'New folder' });
		await dialog.getByRole('textbox', { name: 'Name' }).fill('Fresh');
		await dialog.getByRole('button', { name: 'Create' }).click();
		await expect.element(row(l, 'Fresh')).toBeVisible();

		await row(l, 'a.txt').click();
		await page.getByRole('button', { name: 'Rename' }).click();
		dialog = page.getByRole('dialog', { name: 'Rename' });
		await dialog.getByRole('textbox', { name: 'Name' }).fill('c.txt');
		await dialog.getByRole('button', { name: 'Rename' }).click();
		await expect.element(row(l, 'c.txt')).toBeVisible();

		await row(l, 'c.txt').click();
		await page.getByRole('button', { name: 'Delete' }).click();
		await page
			.getByRole('dialog', { name: 'Delete c.txt?' })
			.getByRole('button', { name: 'Delete' })
			.click();
		await vi.waitFor(() => expect(api.calls).toContain('remove c.txt'));
		expect(row(l, 'c.txt').query()).toBeNull();
	});

	it("follows the share's rights", async () => {
		await setup(['list', 'download']);
		await openPeer(right());
		await row(right(), 'a.txt').click();
		await expect.element(page.getByRole('button', { name: 'Delete' })).toBeDisabled();
		await expect.element(page.getByRole('button', { name: 'New folder' })).toBeDisabled();
		await expect
			.element(page.getByRole('button', { name: 'Move to the other pane' }))
			.toBeDisabled();
		await expect
			.element(page.getByRole('button', { name: 'Copy to the other pane' }))
			.toBeEnabled();
		// Nothing can go into this share.
		await row(left(), 'b.txt').click();
		await expect
			.element(page.getByRole('button', { name: 'Copy to the other pane' }))
			.toBeDisabled();
	});

	it('works from the keyboard', async () => {
		await setup();
		await row(left(), 'Docs').click();
		await userEvent.keyboard('{Enter}');
		await expect.element(row(left(), 'note.txt')).toBeVisible();
		await userEvent.keyboard('{Backspace}');
		await expect.element(row(left(), 'Docs')).toBeVisible();
		await openPeer(right());
		await row(left(), 'b.txt').click();
		await userEvent.keyboard('{F5}');
		await vi.waitFor(() => expect(api.calls).toContain('upload b.txt fail'));
	});

	it('says when no peer shares anything', async () => {
		await render(FilesScreen, {
			api: createMockFilesApi({ home: { me: {} } }),
			peers: [],
			watch: vi.fn()
		});
		await expect
			.element(left().getByRole('combobox', { name: 'Location' }))
			.toHaveValue('local:/home/me');
		await expect.element(page.getByText('This folder is empty').first()).toBeVisible();
	});

	it('shows one pane at a time on phones (T-1507)', async () => {
		await page.viewport(400, 800);
		await setup();
		const panes = page.getByRole('group', { name: 'Panes' });
		await expect.element(row(left(), 'b.txt')).toBeVisible();
		expect(right().query()).toBeNull();
		await panes.getByRole('button', { name: 'Right pane' }).click();
		await expect
			.element(panes.getByRole('button', { name: 'Right pane' }))
			.toHaveAttribute('aria-pressed', 'true');
		expect(left().query()).toBeNull();
		await openPeer(right());
		await panes.getByRole('button', { name: 'Left pane' }).click();
		await row(left(), 'b.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('upload b.txt fail'));
		await panes.getByRole('button', { name: 'Right pane' }).click();
		await expect.element(row(right(), 'b.txt')).toBeVisible();
	});

	it("lists Android's storage once access to files is granted (T-1507)", async () => {
		const storage = createMockStorage(false);
		const files = createMockFilesApi(
			{ storage: { emulated: { '0': { DCIM: {}, 'a.jpg': 'jpeg' } } } },
			[],
			[
				{ kind: 'storage', name: '', path: '/storage/emulated/0' },
				{ kind: 'card', name: '1A2B-3C4D', path: '/storage/1A2B-3C4D' }
			]
		);
		await render(FilesScreen, { api: files, peers: [], watch: vi.fn(), storage, trash: false });
		await expect
			.element(
				page.getByText("To open this device's files, NodeTalk needs access to all files.")
			)
			.toBeVisible();
		await page.getByRole('button', { name: 'Allow access…' }).click();
		expect(storage.requests).toBe(1);
		storage.grant();
		window.dispatchEvent(new Event('focus'));
		await expect.element(row(left(), 'a.jpg')).toBeVisible();
		expect(page.getByRole('button', { name: 'Allow access…' }).query()).toBeNull();
		const where = left().getByRole('combobox', { name: 'Location' });
		await expect.element(where).toHaveValue('local:/storage/emulated/0');
		await expect
			.element(where.getByRole('option', { name: 'Internal storage' }))
			.toBeInTheDocument();
		await expect
			.element(where.getByRole('option', { name: 'Memory card 1A2B-3C4D' }))
			.toBeInTheDocument();
		// No trash on Android.
		await row(left(), 'a.jpg').click();
		await page.getByRole('button', { name: 'Delete' }).click();
		await expect
			.element(
				page
					.getByRole('dialog', { name: 'Delete a.jpg?' })
					.getByText('It is gone for good: this device has no trash.')
			)
			.toBeVisible();
	});

	it('shows thumbnails of pictures in the grid only (T-1509)', async () => {
		await setup();
		const l = left();
		await expect.element(row(l, 'cat.png')).toBeVisible();
		expect(api.calls.filter((c) => c.startsWith('thumb'))).toEqual([]);
		await l.getByRole('button', { name: 'Grid' }).click();
		await expect
			.element(l.getByRole('button', { name: 'Grid' }))
			.toHaveAttribute('aria-pressed', 'true');
		await vi.waitFor(() => expect(api.calls).toContain('thumb cat.png'));
		await vi.waitFor(() =>
			expect(row(l, 'cat.png').element().querySelector('img')?.getAttribute('src')).toMatch(
				/^data:image/
			)
		);
		expect(row(l, 'a.txt').element().querySelector('img')).toBeNull();
		expect(api.calls).not.toContain('thumb a.txt');
		expect(api.views).toEqual({ 0: 'grid' });
		// Back to the list: icons again.
		await l.getByRole('button', { name: 'List' }).click();
		expect(row(l, 'cat.png').element().querySelector('img')).toBeNull();
	});

	it("needs the download right for a peer's pictures (T-1509)", async () => {
		await setup(['list']);
		const r = right();
		await openPeer(r);
		await r.getByRole('button', { name: 'Grid' }).click();
		await expect.element(row(r, 'dog.jpg')).toBeVisible();
		await new Promise((res) => setTimeout(res, 100));
		expect(api.calls).not.toContain('thumb dog.jpg');
	});

	it('shows no thumbnails when they are turned off (T-1509)', async () => {
		api = createMockFilesApi({ home: { me: { 'cat.png': 'png' } } }, [], undefined, {
			thumbs: false,
			views: { 1: 'grid' }
		});
		await render(FilesScreen, { api, peers: [], watch: vi.fn() });
		const r = right();
		// The remembered view.
		await expect
			.element(r.getByRole('button', { name: 'Grid' }))
			.toHaveAttribute('aria-pressed', 'true');
		await expect.element(row(r, 'cat.png')).toBeVisible();
		await new Promise((res) => setTimeout(res, 100));
		expect(api.calls.filter((c) => c.startsWith('thumb'))).toEqual([]);
		expect(row(r, 'cat.png').element().querySelector('img')).toBeNull();
	});

	it('copies and moves between two folders of this device (T-1510)', async () => {
		await setup();
		await row(right(), 'Docs').dblClick();
		await expect.element(row(right(), 'note.txt')).toBeVisible();
		await row(left(), 'a.txt').click();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('local a.txt fail copy'));
		expect(watchLocal).toHaveBeenCalledTimes(1);
		await expect.element(row(right(), 'a.txt')).toBeVisible();
		await expect.element(row(left(), 'a.txt')).toBeVisible();

		await row(left(), 'b.txt').click();
		await page.getByRole('button', { name: 'Move to the other pane' }).click();
		await vi.waitFor(() => expect(api.calls).toContain('local b.txt fail move'));
		await expect.element(row(right(), 'b.txt')).toBeVisible();
		await vi.waitFor(() => expect(row(left(), 'b.txt').query()).toBeNull());
	});

	it('asks about a taken name and reports a failed copy (T-1510)', async () => {
		await setup();
		watchLocal.mockResolvedValue(false);
		// Both panes show the home folder: a copy needs a new name.
		await row(left(), 'a.txt').click();
		await expect
			.element(page.getByRole('button', { name: 'Move to the other pane' }))
			.toBeDisabled();
		await page.getByRole('button', { name: 'Copy to the other pane' }).click();
		await page
			.getByRole('dialog', { name: 'a.txt already exists' })
			.getByRole('button', { name: 'Keep both' })
			.click();
		await vi.waitFor(() => expect(api.calls).toContain('local a.txt keep_both copy'));
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent('a.txt was not copied. See Transfers.');
	});

	it('says a peer may not have trusted us and reloads when it does (T-1511)', async () => {
		api = createMockFilesApi({ home: { me: {} } }, [{ id: 'p', shares: [] }]);
		const versions = $state<Record<string, number>>({});
		await render(FilesScreen, {
			api,
			peers: [pat],
			watch: () => Promise.resolve(true),
			sharesVersion: (id: string) => versions[id] ?? 0
		});
		await left().getByRole('combobox', { name: 'Location' }).selectOptions('pat');
		await expect
			.element(
				left().getByText('pat shares nothing with you yet. They may not have trusted you.')
			)
			.toBeVisible();
		// pat trusts us and says its shares changed.
		api.peers[0].shares.push({ id: 's', name: 'Team', rights: ['list'], files: {} });
		versions.p = 1;
		await expect.element(row(left(), 'Team')).toBeVisible();
	});
});
