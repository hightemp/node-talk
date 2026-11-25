import { describe, expect, it } from 'vitest';
import { createMockSettingsApi } from './api.ts';
import { SettingsStore } from './store.svelte.ts';

describe('SettingsStore', () => {
	it('loads stored values over the defaults', async () => {
		const api = createMockSettingsApi({ 'net.tcp_port': '45900', 'chat.send_key': '' });
		const s = new SettingsStore(api);
		await s.load();
		expect(s.loaded).toBe(true);
		expect(s.get('net.tcp_port')).toBe('45900');
		expect(s.get('chat.send_key')).toBe('enter');
		expect(s.flag('tray.close_to_tray')).toBe(true);
	});

	it('saves at once and rolls back a refused value', async () => {
		const api = createMockSettingsApi(
			{},
			{ reject: (k, v) => (k === 'net.peer_timeout' && v === '1' ? 'bad' : null) }
		);
		const s = new SettingsStore(api);
		await s.load();
		await s.save('chat.read_receipts', '0');
		expect(s.flag('chat.read_receipts')).toBe(false);
		expect(api.values.get('chat.read_receipts')).toBe('0');
		const saving = s.save('net.peer_timeout', '1');
		expect(s.get('net.peer_timeout')).toBe('1');
		await expect(saving).rejects.toThrow('bad');
		expect(s.get('net.peer_timeout')).toBe('20');
	});
});
