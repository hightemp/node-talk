// What the settings screen needs from the app (T-812): raw settings plus
// the few that have their own command because applying them does more
// than storing a value.
import { call, commands } from '#lib/ipc/index.ts';
import type {
	AppInfo,
	DeviceStatus,
	IdentityInfo,
	TitlebarInfo,
	TitlebarMode
} from '#lib/ipc/bindings.ts';
import { setLanguage } from '#lib/i18n/index.ts';
import { isTauri } from '#lib/stores/app.ts';
import {
	MOCK_LEGACY_PEER_ID,
	createMockImportApi,
	type ImportApi
} from '#lib/features/import/import.ts';

export interface SettingsApi extends ImportApi {
	get(key: string): Promise<string | null>;
	set(key: string, value: string): Promise<void>;
	identity(): Promise<IdentityInfo>;
	setDisplayName(name: string): Promise<void>;
	appInfo(): Promise<AppInfo>;
	autostart(): Promise<boolean>;
	setAutostart(on: boolean): Promise<void>;
	setTitlebar(mode: TitlebarMode): Promise<TitlebarInfo>;
	/** Applies the UI language and stores the preference. */
	setLanguage(preference: string): Promise<void>;
	setDnd(on: boolean): Promise<void>;
	/** Android permissions (T-1102); desktop reports everything allowed. */
	deviceStatus(): Promise<DeviceStatus>;
	/** Asks for the notification permission; resolves to the new state. */
	requestNotifications(): Promise<string>;
	/** Opens the system "allow in background" dialog. */
	requestBatteryExemption(): Promise<void>;
	/** Android foreground service on/off (T-1103); stores the setting. */
	setForegroundService(on: boolean): Promise<void>;
}

const ok = async (p: Promise<unknown>) => {
	await p;
};

export const tauriSettingsApi: SettingsApi = {
	get: (key) => call(commands.getSetting(key)),
	set: (key, value) => ok(call(commands.setSetting(key, value))),
	identity: () => commands.identity(),
	setDisplayName: (name) => ok(call(commands.setDisplayName(name))),
	appInfo: () => commands.appInfo(),
	autostart: () => call(commands.autostartEnabled()),
	setAutostart: (on) => ok(call(commands.setAutostart(on))),
	setTitlebar: (mode) => call(commands.setTitlebarMode(mode)),
	setLanguage,
	setDnd: (on) => ok(call(commands.setDnd(on))),
	deviceStatus: () => call(commands.deviceStatus()),
	requestNotifications: () => call(commands.requestNotifications()),
	requestBatteryExemption: () => ok(call(commands.requestBatteryExemption())),
	setForegroundService: (on) => ok(call(commands.setForegroundService(on))),
	legacyStatus: () => call(commands.legacyStatus()),
	importLegacy: (path, adopt) => call(commands.importLegacy(path, adopt))
};

export interface MockSettingsApi extends SettingsApi {
	values: Map<string, string>;
	calls: Record<string, unknown[][]>;
}

/** In-memory settings for tests and the browser demo. */
export function createMockSettingsApi(
	seed: Record<string, string> = {},
	opts: {
		platform?: string;
		reject?: (key: string, value: string) => string | null;
		/** 0.1.x data on the device: none, found, or copied in at first start. */
		legacy?: 'none' | 'found' | 'imported';
		/** App version reported by `appInfo`. */
		version?: string;
	} = {}
): MockSettingsApi {
	const legacy = createMockImportApi(opts.legacy ?? 'none');
	// Android starts with nothing granted; desktop has nothing to grant.
	const android = opts.platform === 'android';
	const device = { notifications: android ? 'prompt' : 'granted', battery_exempt: !android };
	const values = new Map(Object.entries(seed));
	const calls: Record<string, unknown[][]> = {};
	const record = (name: string, args: unknown[]) => (calls[name] ??= []).push(args);
	let autostart = false;
	let nick = values.get('display_name') ?? 'me@desk';
	return {
		values,
		calls,
		get: (key) => Promise.resolve(values.get(key) ?? null),
		set: (key, value) => {
			record('set', [key, value]);
			const err = opts.reject?.(key, value);
			if (err) return Promise.reject(new Error(err));
			values.set(key, value);
			return Promise.resolve();
		},
		identity: () =>
			Promise.resolve({
				// A first-start import keeps the 0.1.x identity.
				peer_id: opts.legacy === 'imported' ? MOCK_LEGACY_PEER_ID : 'demo-peer-0001',
				fingerprint: 'fp',
				public_key: 'pk',
				safety_code:
					'12345 67890 12345 67890 12345 67890 12345 67890 12345 67890 12345 67890',
				nick
			}),
		setDisplayName: (name) => {
			record('setDisplayName', [name]);
			nick = name;
			return Promise.resolve();
		},
		appInfo: () =>
			Promise.resolve({
				version: opts.version ?? '1.0.0-dev',
				platform: opts.platform ?? 'linux'
			}),
		autostart: () => Promise.resolve(autostart),
		setAutostart: (on) => {
			record('setAutostart', [on]);
			autostart = on;
			return Promise.resolve();
		},
		setTitlebar: (mode) => {
			record('setTitlebar', [mode]);
			values.set('ui.titlebar', mode);
			return Promise.resolve({ mode, custom: mode !== 'system', platform: 'linux' });
		},
		setLanguage: (preference) => {
			record('setLanguage', [preference]);
			values.set('i18n.language', preference);
			return Promise.resolve();
		},
		setDnd: (on) => {
			record('setDnd', [on]);
			values.set('notifications.dnd', on ? '1' : '0');
			return Promise.resolve();
		},
		deviceStatus: () => Promise.resolve({ ...device }),
		requestNotifications: () => {
			record('requestNotifications', []);
			device.notifications = 'granted';
			return Promise.resolve(device.notifications);
		},
		requestBatteryExemption: () => {
			record('requestBatteryExemption', []);
			device.battery_exempt = true;
			return Promise.resolve();
		},
		setForegroundService: (on) => {
			record('setForegroundService', [on]);
			values.set('android.foreground_service', on ? '1' : '0');
			return Promise.resolve();
		},
		legacyStatus: () => legacy.legacyStatus(),
		importLegacy: (path, adopt) => {
			record('importLegacy', [path, adopt]);
			return legacy.importLegacy(path, adopt);
		}
	};
}

let demo: MockSettingsApi | undefined;

/**
 * Initial settings of the browser demo: the first-run wizard is skipped
 * unless the query has `onboarding`, and `ui.*` / `i18n.*` parameters
 * (theme, density, language…) are stored as given, so screenshots and E2E tests can open
 * any appearance directly (T-1301, T-1303).
 */
export function demoSeed(query: string): Record<string, string> {
	const params = new URLSearchParams(query);
	const seed: Record<string, string> = params.has('onboarding') ? {} : { 'ui.onboarded': '1' };
	for (const [key, value] of params) if (/^(ui|i18n)\./.test(key)) seed[key] = value;
	return seed;
}

/**
 * The app's settings API: the core inside Tauri, in-memory settings in a
 * plain browser (see `demoSeed`); `?legacy=found|imported` adds 0.1.x data.
 */
export function appSettingsApi(): SettingsApi {
	if (isTauri()) return tauriSettingsApi;
	const query = typeof location === 'undefined' ? '' : location.search;
	const legacy = /legacy=(found|imported)/.exec(query)?.[1] as 'found' | 'imported' | undefined;
	return (demo ??= createMockSettingsApi(demoSeed(query), { legacy }));
}
