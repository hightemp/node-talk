import { afterEach, describe, expect, it } from 'vitest';
import { i18n } from '#lib/i18n/index.ts';
import { ROWS, SECTIONS, searchRows, visibleSections } from './schema.ts';

describe('settings schema', () => {
	afterEach(() => i18n.setLocale('en'));

	it('has unique rows in known sections', () => {
		const ids = ROWS.map((r) => r.id);
		expect(new Set(ids).size).toBe(ids.length);
		const sections = new Set(SECTIONS.map((s) => s.id));
		for (const r of ROWS) expect(sections.has(r.section)).toBe(true);
	});

	it('hides desktop-only sections on mobile', () => {
		expect(visibleSections(true).map((s) => s.id)).toContain('system');
		expect(visibleSections(false).map((s) => s.id)).not.toContain('system');
		// Sharing on Android comes with T-1507.
		expect(visibleSections(false).map((s) => s.id)).not.toContain('sharing');
	});

	it('searches labels, section titles and keywords', () => {
		const all = visibleSections(true);
		expect(searchRows('  ', all)).toBeNull();
		expect([...searchRows('port', all)!]).toEqual([
			'discovery_port',
			'multicast_port',
			'tcp_port'
		]);
		expect(searchRows('tray', all)).toEqual(
			new Set(['start_in_tray', 'minimize_to_tray', 'close_to_tray'])
		);
		expect(searchRows('do not disturb', all)).toEqual(new Set(['dnd']));
		expect(searchRows('whole computer', all)).toEqual(new Set(['shares']));
		expect(searchRows('sharing', all)).toEqual(new Set(['sharing_enabled', 'shares']));
		expect(searchRows('tray', visibleSections(false))!.size).toBe(0);
		expect(searchRows('xyzzy', all)!.size).toBe(0);
		// Word starts: "port" is not "Import"; punctuation is matched as is.
		expect(searchRows('port', all)!.has('legacy_import')).toBe(false);
		expect(searchRows('0.1', all)!.has('legacy_import')).toBe(true);
	});

	it('searches the current language too', () => {
		i18n.setLocale('ru');
		const all = visibleSections(true);
		expect(searchRows('порт', all)!.has('tcp_port')).toBe(true);
		// English keywords keep working in Russian.
		expect(searchRows('zoom', all)).toEqual(new Set(['scale']));
	});
});
