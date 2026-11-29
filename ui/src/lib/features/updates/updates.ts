// Updates in the UI (T-1210, PRD §5.12 FR-UP10): what the core offers and
// how this installation takes it. `tauriUpdatesApi` talks to Rust;
// `createMockUpdatesApi` is for tests and the browser demo.
import { renderMarkdown } from '#lib/features/chat/markdown.ts';
import { call, commands } from '#lib/ipc/index.ts';
import type {
	InstallInfo,
	InstallOutcome_Serialize,
	UpdateChannel,
	UpdateMode,
	UpdateOffer_Serialize,
	UpdateStatus_Serialize
} from '#lib/ipc/bindings.ts';

export type UpdateOffer = UpdateOffer_Serialize;
export type UpdateStatus = UpdateStatus_Serialize;
export type InstallOutcome = InstallOutcome_Serialize;
export type { InstallInfo, UpdateChannel, UpdateMode };

export const MODE_KEY = 'update.mode';
export const CHANNEL_KEY = 'update.channel';

/** Release notes (CHANGELOG Markdown) as safe HTML: the chat subset, with
 *  headings shown as bold lines (the chat renderer has none). */
export function renderNotes(notes: string): string {
	return renderMarkdown(notes.replace(/^#{1,6}\s+(.+?)\s*#*$/gm, '**$1**'));
}

/** The channel a build follows until the user picks one, as in the core
 *  (`Channel::default_for`): pre-releases (`-alpha`, `-rc`…) on beta. */
export function defaultChannel(version: string): 'stable' | 'beta' {
	return /^\d+\.\d+\.\d+-/.test(version.trim().replace(/^v/, '')) ? 'beta' : 'stable';
}
export const SKIPPED_KEY = 'update.skipped';
/** Where release notes live on the web. */
export const RELEASES_URL = 'https://github.com/hightemp/node-talk/releases';

export interface UpdatesApi {
	status(): Promise<UpdateStatus>;
	/** "Check now"; also arrives as an `update_available` core event. */
	check(): Promise<UpdateOffer | null>;
	skip(version: string): Promise<void>;
	setSetting(key: string, value: string): Promise<void>;
	installInfo(): Promise<InstallInfo>;
	install(onQuit: boolean): Promise<InstallOutcome>;
	installFile(path: string): Promise<InstallOutcome>;
	/** The version this start updated from, once ("What's new"). */
	updatedFrom(): Promise<string | null>;
	openUrl(url: string): Promise<void>;
}

const ok = async (p: Promise<unknown>) => {
	await p;
};

export const tauriUpdatesApi: UpdatesApi = {
	status: () => call(commands.updateStatus()),
	check: () => call(commands.checkUpdates()),
	skip: (v) => ok(call(commands.skipUpdate(v))),
	setSetting: (k, v) => ok(call(commands.setSetting(k, v))),
	installInfo: () => commands.updateInstallInfo(),
	install: (onQuit) => call(commands.installUpdate(onQuit)),
	installFile: (path) => call(commands.installUpdateFile(path)),
	updatedFrom: () => commands.updatedFrom(),
	openUrl: (url) => ok(call(commands.openUrl(url)))
};

/** What the dialog offers for an update on this installation. */
export type OfferAction = 'install' | 'download';

export function offerAction(info: InstallInfo | null, offer: UpdateOffer): OfferAction {
	if (offer.manual || !info || info.kind === 'link') return 'download';
	return 'install';
}

/** Release page of a version (notes for "What's new"). */
export const releaseUrl = (version: string): string =>
	`${RELEASES_URL}/tag/v${version.replace(/^v/, '')}`;

export interface MockUpdatesOptions {
	status?: Partial<UpdateStatus>;
	offer?: UpdateOffer | null;
	info?: Partial<InstallInfo>;
	updatedFrom?: string | null;
	outcome?: Partial<InstallOutcome>;
}

export interface MockUpdatesApi extends UpdatesApi {
	calls: Record<string, unknown[][]>;
}

export function makeOffer(o: Partial<UpdateOffer> = {}): UpdateOffer {
	return {
		version: '1.1.0',
		channel: 'stable',
		notes: '- Faster transfers\n- Fixes',
		notes_url: releaseUrl('1.1.0'),
		critical: false,
		manual: false,
		...o
	};
}

export function createMockUpdatesApi(opts: MockUpdatesOptions = {}): MockUpdatesApi {
	const calls: Record<string, unknown[][]> = {};
	const record = (name: string, args: unknown[]) => (calls[name] ??= []).push(args);
	let status: UpdateStatus = {
		available: true,
		mode: 'notify',
		channel: 'stable',
		current: '1.0.0',
		last_check: 0,
		skipped: null,
		offer: null,
		...opts.status
	};
	const offer = opts.offer === undefined ? null : opts.offer;
	return {
		calls,
		status: () => Promise.resolve({ ...status }),
		check: () => {
			record('check', []);
			status = { ...status, last_check: 1_800_000_000, offer };
			return Promise.resolve(offer);
		},
		skip: (v) => {
			record('skip', [v]);
			status = { ...status, skipped: v, offer: null };
			return Promise.resolve();
		},
		setSetting: (k, v) => {
			record('setSetting', [k, v]);
			if (k === MODE_KEY) status = { ...status, mode: v as UpdateMode };
			if (k === CHANNEL_KEY) status = { ...status, channel: v as UpdateChannel };
			if (k === SKIPPED_KEY) status = { ...status, skipped: v || null };
			return Promise.resolve();
		},
		installInfo: () =>
			Promise.resolve({ kind: 'self_update', download_page: RELEASES_URL, ...opts.info }),
		install: (onQuit) => {
			record('install', [onQuit]);
			return Promise.resolve({
				started: !onQuit,
				blocked: null,
				on_quit: onQuit,
				...opts.outcome
			});
		},
		installFile: (path) => {
			record('installFile', [path]);
			return Promise.resolve({
				started: true,
				blocked: null,
				on_quit: false,
				...opts.outcome
			});
		},
		updatedFrom: () => Promise.resolve(opts.updatedFrom ?? null),
		openUrl: (url) => {
			record('openUrl', [url]);
			return Promise.resolve();
		}
	};
}
