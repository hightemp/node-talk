import { describe, expect, it } from 'vitest';
import {
	canAdopt,
	countsText,
	createMockImportApi,
	reportText,
	wizardHasImport,
	type ImportReport
} from './import.ts';

const report = (over: Partial<ImportReport> = {}): ImportReport => ({
	source: '/old/nodetalk.sqlite',
	at: 1_700_000_000,
	fresh: true,
	peers: 3,
	messages: 1,
	transfers: 0,
	events: 4,
	settings: 2,
	identity: 'same',
	...over
});

describe('0.1.x import (T-1002)', () => {
	it('shows the wizard step for a fresh import or data to import', () => {
		expect(wizardHasImport(null)).toBe(false);
		expect(wizardHasImport({ found: null, last: null })).toBe(false);
		expect(wizardHasImport({ found: null, last: report() })).toBe(true);
		expect(wizardHasImport({ found: null, last: report({ fresh: false }) })).toBe(false);
	});

	it('lists non-zero counts with plurals', () => {
		expect(countsText(report())).toBe('3 peers, 1 message, 4 log events');
		expect(countsText(report({ peers: 0, messages: 0, events: 0 }))).toBe('nothing new');
		expect(reportText(report())).toMatch(/^Imported from NodeTalk 0\.1\.x on .+: 3 peers/);
		expect(reportText(report({ fresh: false, transfers: 1 }))).toMatch(/1 file/);
	});

	it('offers the old identity only when it differs', () => {
		const found = (peer_id: string) => ({
			path: 'p',
			peer_id,
			nick: 'n',
			peers: 0,
			messages: 0,
			transfers: 0,
			events: 0
		});
		expect(canAdopt(found('a'), 'b')).toBe(true);
		expect(canAdopt(found('a'), 'a')).toBe(false);
		expect(canAdopt(null, 'a')).toBe(false);
		expect(canAdopt(found('a'), undefined)).toBe(false);
	});

	it('mock re-import adds nothing the second time', async () => {
		const api = createMockImportApi('found', () => 5);
		const first = await api.importLegacy(null, false);
		expect(first.peers).toBe(3);
		const again = await api.importLegacy(null, false);
		expect(countsText(again)).toBe('nothing new');
		expect((await api.legacyStatus()).last).toEqual(again);
		await expect(createMockImportApi('none').importLegacy(null, false)).rejects.toThrow();
	});
});
