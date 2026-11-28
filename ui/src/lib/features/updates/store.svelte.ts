// Update state for the titlebar, the dialog and Settings → Updates
// (T-1210). Offers come from "Check now" and from the core's scheduled
// checks (`update_available` events).
import type { CoreEvent } from '#lib/ipc/backend.ts';
import {
	CHANNEL_KEY,
	MODE_KEY,
	SKIPPED_KEY,
	offerAction,
	type InstallInfo,
	type InstallOutcome,
	type OfferAction,
	type UpdateChannel,
	type UpdateMode,
	type UpdateOffer,
	type UpdateStatus,
	type UpdatesApi
} from './updates.ts';

export class UpdatesStore {
	status = $state<UpdateStatus | null>(null);
	info = $state<InstallInfo | null>(null);
	offer = $state<UpdateOffer | null>(null);
	/** The release notes dialog. */
	dialogOpen = $state(false);
	checking = $state(false);
	/** The version this start updated from ("What's new"), once. */
	updatedFrom = $state<string | null>(null);

	constructor(private api: UpdatesApi) {}

	async load(): Promise<void> {
		const [status, info, from] = await Promise.all([
			this.api.status(),
			this.api.installInfo(),
			this.api.updatedFrom().catch(() => null)
		]);
		this.status = status;
		this.info = info;
		this.offer = status.offer;
		this.updatedFrom = from;
	}

	/** What the offer means here: install in place or download by hand. */
	get action(): OfferAction | null {
		return this.offer ? offerAction(this.info, this.offer) : null;
	}

	handle(event: CoreEvent): void {
		if (event.kind !== 'update_available') return;
		this.offer = event.offer;
		// "Download automatically and offer a restart": show it right away.
		if (this.status?.mode === 'auto') this.dialogOpen = true;
	}

	async check(): Promise<UpdateOffer | null> {
		this.checking = true;
		try {
			this.offer = await this.api.check();
			this.status = await this.api.status();
			return this.offer;
		} finally {
			this.checking = false;
		}
	}

	async skip(): Promise<void> {
		if (!this.offer) return;
		await this.api.skip(this.offer.version);
		this.offer = null;
		this.dialogOpen = false;
		this.status = await this.api.status();
	}

	async clearSkipped(): Promise<void> {
		await this.api.setSetting(SKIPPED_KEY, '');
		this.status = await this.api.status();
	}

	async setMode(mode: UpdateMode): Promise<void> {
		await this.api.setSetting(MODE_KEY, mode);
		if (this.status) this.status = { ...this.status, mode };
	}

	async setChannel(channel: UpdateChannel): Promise<void> {
		await this.api.setSetting(CHANNEL_KEY, channel);
		if (this.status) this.status = { ...this.status, channel };
	}

	install(onQuit = false): Promise<InstallOutcome> {
		return this.api.install(onQuit);
	}

	installFile(path: string): Promise<InstallOutcome> {
		return this.api.installFile(path);
	}

	openUrl(url: string): Promise<void> {
		return this.api.openUrl(url);
	}
}
