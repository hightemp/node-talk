// NodeTalk 0.1.x import (T-1002): what the onboarding step and the
// Settings entry show. The core does the work (T-1001).
import { i18n, t } from '#lib/i18n/index.ts';
import { formatDate } from '#lib/i18n/format.ts';
import type { ImportReport, LegacyDb, LegacyStatus_Serialize } from '#lib/ipc/bindings.ts';

export type LegacyStatus = LegacyStatus_Serialize;
export type { ImportReport, LegacyDb };

/** What the import API needs (part of SettingsApi). */
export interface ImportApi {
	legacyStatus(): Promise<LegacyStatus>;
	importLegacy(path: string | null, adoptIdentity: boolean): Promise<ImportReport>;
}

/**
 * Whether the wizard has an import step: 0.1.x data was copied in on
 * this first start, or there is some to import.
 */
export const wizardHasImport = (s: LegacyStatus | null): boolean =>
	!!s && (!!s.found || !!s.last?.fresh);

type Counts = Pick<ImportReport, 'peers' | 'messages' | 'transfers' | 'events'>;

/** "3 peers, 5 messages, 2 files" — zero counts left out ("nothing new"). */
export function countsText(c: Counts): string {
	const parts = [
		c.peers && t('import.count_peers', { count: c.peers }),
		c.messages && t('import.count_messages', { count: c.messages }),
		c.transfers && t('import.count_files', { count: c.transfers }),
		c.events && t('import.count_events', { count: c.events })
	].filter((p): p is string => !!p);
	return parts.length ? parts.join(', ') : t('import.nothing_new');
}

/** The result line of an import. */
export function reportText(r: ImportReport): string {
	const date = formatDate(r.at, i18n.locale, { dateStyle: 'medium', timeStyle: 'short' });
	return t(r.fresh ? 'import.done_fresh' : 'import.done_merge', {
		date,
		counts: countsText(r)
	});
}

/** The old identity can be taken over (it differs and was not adopted). */
export const canAdopt = (found: LegacyDb | null, peerId: string | undefined): boolean =>
	!!found?.peer_id && !!peerId && found.peer_id !== peerId;

/** `peer_id` of the 0.1.x database in the stand-in below. */
export const MOCK_LEGACY_PEER_ID = '11111111-2222-4333-8444-555555555555';

/** A stand-in for tests and the browser demo. */
export function createMockImportApi(
	mode: 'none' | 'found' | 'imported' = 'none',
	now = () => Math.floor(Date.now() / 1000)
): ImportApi & { calls: [string | null, boolean][] } {
	const found: LegacyDb = {
		path: '/home/me/.local/share/NodeTalk/NodeTalk/nodetalk.sqlite',
		peer_id: MOCK_LEGACY_PEER_ID,
		nick: 'me@desk',
		peers: 3,
		messages: 120,
		transfers: 4,
		events: 30
	};
	const report = (fresh: boolean, added: boolean, adopt: boolean): ImportReport => ({
		source: found.path,
		at: now(),
		fresh,
		peers: added ? found.peers : 0,
		messages: added ? found.messages : 0,
		transfers: added ? found.transfers : 0,
		events: added ? found.events : 0,
		settings: added ? 6 : 0,
		identity: fresh ? 'same' : adopt ? 'adopted' : 'differs'
	});
	let last: ImportReport | null = mode === 'imported' ? report(true, true, false) : null;
	const calls: [string | null, boolean][] = [];
	return {
		calls,
		legacyStatus: () => Promise.resolve({ found: mode === 'none' ? null : found, last }),
		importLegacy: (path, adopt) => {
			calls.push([path, adopt]);
			if (mode === 'none' && path === null)
				return Promise.reject(new Error('no NodeTalk 0.1.x database found'));
			last = report(false, last === null, adopt);
			return Promise.resolve(last);
		}
	};
}
