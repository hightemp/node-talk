// Settings values for the screen (T-812): loaded once, saved on every
// change ("no Save button", PRD §5.8), rolled back when the core refuses.
import { SvelteMap } from 'svelte/reactivity';
import type { SettingsApi } from './api.ts';

/** Keys the screen edits directly, with the core defaults. */
export const DEFAULTS = {
	'chat.send_key': 'enter',
	'chat.message_style': 'bubbles',
	'chat.read_receipts': '1',
	'chat.markdown': '1',
	'chat.queue_ttl_secs': '0',
	downloads_dir: '',
	'files.auto_accept': '0',
	'files.auto_accept_max_mb': '100',
	'net.max_parallel_transfers': '3',
	'net.chunk_size': '262144',
	'notifications.enabled': '1',
	'notifications.preview': '1',
	'notifications.dnd': '0',
	'notifications.when_focused': '0',
	'tray.start_in_tray': '0',
	'tray.minimize_to_tray': '1',
	'tray.close_to_tray': '1',
	'net.discovery_port': '45821',
	'net.multicast_port': '45822',
	'net.multicast_group': '239.255.42.99',
	'net.tcp_port': '0',
	'net.peer_timeout': '20',
	'i18n.language': 'en',
	'ui.titlebar': 'auto',
	'trust.v1_upgrade': 'auto',
	'compat.reject_downgrade': '1',
	'compat.v1_enabled': '1',
	'android.foreground_service': '1',
	'share.enabled': '0',
	'files.thumbs': '1'
} as const;

export type SettingKey = keyof typeof DEFAULTS;

export class SettingsStore {
	#values = new SvelteMap<string, string>();
	loaded = $state(false);

	constructor(private api: SettingsApi) {}

	async load(): Promise<void> {
		const keys = Object.keys(DEFAULTS) as SettingKey[];
		const got = await Promise.all(keys.map((k) => this.api.get(k).catch(() => null)));
		keys.forEach((k, i) => {
			const v = got[i];
			if (v !== null && v !== '') this.#values.set(k, v);
		});
		this.loaded = true;
	}

	get(key: SettingKey): string {
		return this.#values.get(key) ?? DEFAULTS[key];
	}

	flag(key: SettingKey): boolean {
		return this.get(key) === '1';
	}

	/** Shows the value at once; restores the old one if saving fails. */
	async save(key: SettingKey, value: string): Promise<void> {
		const had = this.#values.get(key);
		this.#values.set(key, value);
		try {
			await this.api.set(key, value);
		} catch (e) {
			if (had === undefined) this.#values.delete(key);
			else this.#values.set(key, had);
			throw e;
		}
	}

	/** Records a value stored elsewhere (language, DND, titlebar commands). */
	remember(key: SettingKey, value: string): void {
		this.#values.set(key, value);
	}
}
