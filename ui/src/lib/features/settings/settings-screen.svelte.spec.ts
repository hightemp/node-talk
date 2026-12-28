import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createMockBackend, makePeer, type MockBackend } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import { ThemeController } from '#lib/theme/controller.svelte.ts';
import { DEFAULT_THEME } from '#lib/theme/theme.ts';
import { createMockSettingsApi, type MockSettingsApi } from './api.ts';
import SettingsScreen from './SettingsScreen.svelte';

describe('SettingsScreen', () => {
	let backend: MockBackend;
	let stores: Stores;
	let api: MockSettingsApi;
	let theme: ThemeController;
	let persist: ReturnType<typeof vi.fn<(key: string, value: string) => Promise<void>>>;

	beforeEach(async () => {
		await page.viewport(1100, 800);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice', trust: 'trusted' }),
				makePeer({ id: 'b', nickname: 'bob', trust: 'blocked' })
			]
		});
		stores = createStores(backend);
		await stores.start();
		api = createMockSettingsApi({ 'net.tcp_port': '45900' });
		persist = vi.fn<(key: string, value: string) => Promise<void>>(() => Promise.resolve());
		theme = new ThemeController(
			{ ...DEFAULT_THEME },
			{
				persist,
				windowBg: () => Promise.resolve(),
				media: { matches: false, addEventListener() {}, removeEventListener() {} }
			}
		);
	});
	afterEach(() => stores.stop());

	const view = (props: Record<string, unknown> = {}) =>
		render(SettingsScreen, { api, stores, theme, desktop: true, ...props });

	it('shows every section and filters rows by search', async () => {
		await view();
		const nav = page.getByRole('navigation', { name: 'Sections' });
		await expect.element(nav.getByRole('button', { name: 'Network' })).toBeVisible();
		await expect.element(nav.getByRole('button', { name: 'System' })).toBeVisible();
		await page.getByRole('searchbox', { name: 'Search settings' }).fill('tray');
		await expect.element(page.getByRole('heading', { name: 'System', level: 2 })).toBeVisible();
		expect(document.querySelectorAll('[data-row]').length).toBe(3);
		expect(page.getByRole('heading', { name: 'Chat', level: 2 }).query()).toBeNull();
		await page.getByRole('searchbox', { name: 'Search settings' }).fill('xyzzy');
		await expect.element(page.getByText('No settings match “xyzzy”')).toBeVisible();
	});

	it('has a sharing section when shares can be managed (T-1505)', async () => {
		const { createMockSharesApi } = await import('#lib/features/sharing/api.ts');
		await view({ sharesApi: createMockSharesApi() });
		await expect
			.element(page.getByRole('heading', { name: 'Sharing', level: 2 }))
			.toBeVisible();
		await expect
			.element(page.getByRole('switch', { name: 'Share folders with trusted peers' }))
			.not.toBeChecked();
	});

	it('shares folders on phones with the system picker (T-1507)', async () => {
		const { createMockSharesApi } = await import('#lib/features/sharing/api.ts');
		const { createMockStorage } = await import('#lib/features/files/storage.ts');
		const sharesApi = createMockSharesApi();
		const pick = vi.fn(() => Promise.resolve('/storage/emulated/0/Music'));
		sharesApi.pickFolder = pick;
		const desktopPick = vi.fn(() => Promise.resolve('/nope'));
		await view({
			desktop: false,
			sharesApi,
			pickFolder: desktopPick,
			storage: createMockStorage(true)
		});
		await page.getByRole('button', { name: 'Share a folder…' }).click();
		await expect
			.element(
				page
					.getByRole('dialog', { name: 'Shared folder' })
					.getByText('/storage/emulated/0/Music')
			)
			.toBeVisible();
		expect(pick).toHaveBeenCalledTimes(1);
		expect(desktopPick).not.toHaveBeenCalled();
		expect(page.getByRole('button', { name: 'Share the whole computer…' }).query()).toBeNull();
	});

	it('turns Files thumbnails off (T-1509)', async () => {
		await view();
		const toggle = page.getByRole('switch', { name: 'Show thumbnails in Files' });
		await expect.element(toggle).toBeChecked();
		await toggle.click();
		await vi.waitFor(() => expect(api.values.get('files.thumbs')).toBe('0'));
		await page.getByRole('searchbox', { name: 'Search settings' }).fill('thumbnail');
		await expect.element(page.getByRole('heading', { name: 'Files', level: 2 })).toBeVisible();
	});

	it('has no sharing section without shares', async () => {
		await view();
		await expect.element(page.getByRole('heading', { name: 'Chat', level: 2 })).toBeVisible();
		expect(page.getByRole('heading', { name: 'Sharing', level: 2 }).query()).toBeNull();
	});

	it('hides desktop-only settings on mobile', async () => {
		await view({ desktop: false });
		await expect.element(page.getByRole('heading', { name: 'Chat', level: 2 })).toBeVisible();
		expect(page.getByRole('heading', { name: 'System', level: 2 }).query()).toBeNull();
		expect(page.getByText('Window titlebar').query()).toBeNull();
	});

	it('saves switches and selects at once', async () => {
		await view();
		const receipts = page.getByRole('switch', { name: 'Send read receipts' });
		await expect.element(receipts).toBeChecked();
		await receipts.click();
		await expect.element(receipts).not.toBeChecked();
		expect(api.values.get('chat.read_receipts')).toBe('0');
		await page.getByRole('radio', { name: 'List' }).click();
		expect(api.values.get('chat.message_style')).toBe('list');
		await page.getByRole('switch', { name: 'Start with the system' }).click();
		expect(api.calls.setAutostart).toEqual([[true]]);
	});

	it('validates network fields before saving', async () => {
		await view();
		const tcp = page.getByRole('textbox', { name: 'TCP port (0 = automatic)' });
		await expect.element(tcp).toHaveValue('45900');
		await tcp.fill('70000');
		await expect.element(page.getByText('Enter a port from 0 to 65535')).toBeVisible();
		await userEvent.tab();
		expect(api.values.get('net.tcp_port')).toBe('45900');
		await tcp.fill('45821');
		await expect.element(page.getByText('This port is already used above')).toBeVisible();
		await tcp.fill('0');
		await userEvent.tab();
		await vi.waitFor(() => expect(api.values.get('net.tcp_port')).toBe('0'));
		const group = page.getByRole('textbox', { name: 'Multicast group' });
		await group.fill('10.0.0.1');
		await expect.element(page.getByText(/IPv4 multicast address/)).toBeVisible();
		await page.getByRole('button', { name: 'Restore defaults' }).click();
		await expect.element(group).toHaveValue('239.255.42.99');
		await vi.waitFor(() => expect(api.values.get('net.tcp_port')).toBe('0'));
	});

	it('changes the display name and refuses an empty one', async () => {
		await view();
		const name = page.getByRole('textbox', { name: 'Display name' });
		await expect.element(name).toHaveValue('me@desk');
		await name.fill('  ');
		await userEvent.keyboard('{Enter}');
		await expect.element(page.getByText('The name cannot be empty')).toBeVisible();
		expect(api.calls.setDisplayName).toBeUndefined();
		await name.fill('Desk 42');
		await userEvent.tab();
		await vi.waitFor(() => expect(api.calls.setDisplayName).toEqual([['Desk 42']]));
	});

	it('previews and applies palettes and theme options live', async () => {
		await view();
		const dark = page.getByRole('radiogroup', { name: 'Dark palette' });
		await expect.element(dark.getByRole('radio', { name: /Graphite/ })).toBeVisible();
		await dark.getByRole('radio', { name: /Graphite/ }).click();
		expect(theme.settings.paletteDark).toBe('graphite');
		expect(persist).toHaveBeenCalledWith('ui.palette_dark', 'graphite');
		await page
			.getByRole('radiogroup', { name: 'Theme' })
			.getByRole('radio', { name: 'Dark', exact: true })
			.click();
		expect(theme.settings.mode).toBe('dark');
		await page.getByRole('radio', { name: 'Compact' }).click();
		expect(theme.settings.density).toBe('compact');
	});

	it('lists trusted and blocked peers with actions', async () => {
		await view();
		await expect.element(page.getByRole('listitem').filter({ hasText: 'alice' })).toBeVisible();
		await page.getByRole('button', { name: 'Unblock' }).click();
		await vi.waitFor(() => expect(backend.calls.setTrust).toEqual([['b', 'unknown']]));
	});

	it('routes DND and language through their own commands', async () => {
		const ondnd = vi.fn();
		await view({ ondnd });
		await page.getByRole('switch', { name: 'Do not disturb' }).click();
		expect(ondnd).toHaveBeenCalledWith(true);
		await page.getByRole('searchbox', { name: 'Search settings' }).fill('language');
		await page.getByRole('combobox', { name: 'Language' }).click();
		await page.getByRole('option', { name: 'Русский' }).click();
		await vi.waitFor(() => expect(api.calls.setLanguage).toEqual([['ru']]));
	});

	it('opens at a section and shows network and folder health (T-814)', async () => {
		const blocked = createMockBackend({
			network: {
				downloads_dir: '/mnt/gone',
				downloads_writable: false,
				addresses: ['10.1.1.1']
			}
		});
		const st = createStores(blocked);
		await st.start();
		const scrolled = vi.spyOn(Element.prototype, 'scrollIntoView');
		await render(SettingsScreen, { api, stores: st, theme, desktop: true, section: 'network' });
		await vi.waitFor(() =>
			expect(
				scrolled.mock.contexts.some((el) => (el as Element).id === 'settings-network')
			).toBe(true)
		);
		await expect.element(page.getByText('10.1.1.1:45823')).toBeVisible();
		await expect
			.element(page.getByRole('alert').getByText(/cannot write to \/mnt\/gone/))
			.toBeVisible();
		scrolled.mockRestore();
		st.stop();
	});

	it('saves the key upgrade policy and the downgrade rule (T-903)', async () => {
		await view();
		await page.getByRole('radio', { name: 'Ask me to confirm the safety code' }).click();
		expect(api.values.get('trust.v1_upgrade')).toBe('ask');
		await page.getByRole('switch', { name: /Refuse unencrypted connections/ }).click();
		expect(api.values.get('compat.reject_downgrade')).toBe('0');
		// T-1003: v1 compatibility is on by default and can be turned off.
		const compat = page.getByRole('switch', { name: 'Compatibility with NodeTalk 0.1.x' });
		await expect.element(compat).toBeChecked();
		await compat.click();
		expect(api.values.get('compat.v1_enabled')).toBe('0');
	});

	it('turns Markdown off (T-908)', async () => {
		await view();
		await page.getByRole('switch', { name: 'Formatting (Markdown)' }).click();
		expect(api.values.get('chat.markdown')).toBe('0');
	});

	it('picks the v2 chunk size (T-911)', async () => {
		await view();
		await page.getByRole('combobox', { name: 'Chunk size for NodeTalk 1.0 peers' }).click();
		await page.getByRole('option', { name: '1 MiB' }).click();
		expect(api.values.get('net.chunk_size')).toBe('1048576');
	});

	it('re-imports 0.1.x data from the Data section (T-1002)', async () => {
		api = createMockSettingsApi({}, { legacy: 'found' });
		const pickDatabase = vi.fn(() => Promise.resolve(null));
		await view({ pickDatabase });
		await page.getByRole('searchbox', { name: 'Search settings' }).fill('import');
		await expect.element(page.getByRole('heading', { name: 'Data', level: 2 })).toBeVisible();
		await page.getByRole('button', { name: 'Choose file…' }).click();
		expect(pickDatabase).toHaveBeenCalled();
		await page.getByRole('button', { name: 'Import', exact: true }).click();
		await vi.waitFor(() => expect(api.calls.importLegacy).toEqual([[null, false]]));
		await expect.element(page.getByRole('button', { name: 'Import again' })).toBeVisible();
	});

	it('shows Android permissions on Android only (T-1102)', async () => {
		await view();
		await expect
			.element(page.getByRole('heading', { name: 'Notifications', level: 2 }))
			.toBeVisible();
		expect(page.getByRole('heading', { name: 'Android permissions' }).query()).toBeNull();
	});

	it('lists the Android permissions with Allow buttons (T-1102)', async () => {
		api = createMockSettingsApi({}, { platform: 'android' });
		await view({ desktop: false });
		await expect
			.element(page.getByRole('heading', { name: 'Android permissions' }))
			.toBeVisible();
		await page.getByRole('button', { name: 'Allow' }).first().click();
		await vi.waitFor(() => expect(api.calls.requestNotifications).toHaveLength(1));
		// T-1103: the foreground service is on by default and can be stopped.
		const service = page.getByRole('switch', { name: 'Keep running in the background' });
		await expect.element(service).toBeChecked();
		await service.click();
		expect(api.calls.setForegroundService).toEqual([[false]]);
	});
});
