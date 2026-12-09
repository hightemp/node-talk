// File transfer presentation (T-805): sizes, durations, speed and ETA,
// and which actions a transfer offers in its current state.
import { detectPlatform } from '#lib/ui/util.ts';
import type { MessageKey } from '#lib/i18n/index.ts';
import type { IconName } from '#lib/icons/index.ts';
import type { Transfer } from '#lib/ipc/backend.ts';

const UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'] as const;

/** "1.5 kB", "20 MB" (binary steps, one decimal below 10). */
export function formatBytes(n: number, locale: string): string {
	let i = 0;
	let v = Math.max(0, n);
	while (v >= 1024 && i < UNITS.length - 1) {
		v /= 1024;
		i++;
	}
	const digits = i > 0 && v < 10 ? 1 : 0;
	if (i === 0) {
		// "512 byte" reads badly; take the narrow unit symbol instead.
		const parts = new Intl.NumberFormat(locale, {
			style: 'unit',
			unit: 'byte',
			unitDisplay: 'narrow'
		}).formatToParts(Math.round(v));
		const num = parts
			.filter((p) => p.type !== 'unit' && p.type !== 'literal')
			.map((p) => p.value)
			.join('');
		const unit = parts.find((p) => p.type === 'unit')?.value ?? 'B';
		return `${num} ${unit}`;
	}
	return new Intl.NumberFormat(locale, {
		style: 'unit',
		unit: UNITS[i],
		unitDisplay: 'short',
		maximumFractionDigits: digits
	}).format(v);
}

/** "42 sec", "2 min 5 sec", "3 hr 20 min" — at most two units. */
export function formatDuration(secs: number, locale: string): string {
	const total = Math.max(1, Math.round(secs));
	const fmt = (v: number, unit: 'second' | 'minute' | 'hour') =>
		new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: 'short' }).format(v);
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = total % 60;
	if (h) return m ? `${fmt(h, 'hour')} ${fmt(m, 'minute')}` : fmt(h, 'hour');
	if (m) return s ? `${fmt(m, 'minute')} ${fmt(s, 'second')}` : fmt(m, 'minute');
	return fmt(s, 'second');
}

interface Sample {
	bytes: number;
	at: number;
	rate: number | null;
}

/**
 * Per-transfer speed from progress events, smoothed exponentially so the
 * ETA does not jump with every chunk. `tau` is the smoothing time (ms).
 */
export class SpeedMeter {
	#samples = new Map<string, Sample>();

	constructor(private tau = 3000) {}

	/** Records progress; returns the smoothed rate in bytes/s, if known. */
	sample(id: string, bytes: number, at: number): number | null {
		const prev = this.#samples.get(id);
		if (!prev || bytes < prev.bytes) {
			this.#samples.set(id, { bytes, at, rate: null });
			return null;
		}
		const dt = at - prev.at;
		if (dt <= 0) return prev.rate;
		const inst = ((bytes - prev.bytes) * 1000) / dt;
		const rate =
			prev.rate === null
				? inst
				: prev.rate + (inst - prev.rate) * (1 - Math.exp(-dt / this.tau));
		this.#samples.set(id, { bytes, at, rate });
		return rate;
	}

	rate(id: string): number | null {
		return this.#samples.get(id)?.rate ?? null;
	}

	forget(id: string): void {
		this.#samples.delete(id);
	}
}

/** Seconds left at `rate` bytes/s, or null when unknown. */
export function eta(t: Transfer, rate: number | null): number | null {
	if (!rate || rate <= 0) return null;
	return Math.max(0, t.file_size - t.bytes_done) / rate;
}

export type FileAction =
	| 'accept'
	| 'accept_to'
	| 'reject'
	| 'pause'
	| 'resume'
	| 'cancel'
	| 'open'
	| 'reveal'
	| 'save_as';

/**
 * Actions for a transfer. On Android (T-1104) files always land in
 * Download/NodeTalk, so there is no "accept to folder", and "show in
 * folder" (the downloads list) only fits received files.
 */
export function fileActions(t: Transfer, android = detectPlatform() === 'android'): FileAction[] {
	const out = t.direction === 'outgoing';
	const reveal: FileAction[] = android && out ? [] : ['reveal'];
	// A copy between two peers' shares (T-1504) passes through: no file here.
	const local = t.local_path !== '';
	switch (t.state) {
		case 'pending':
			// Share transfers (T-1503) start by themselves.
			return out || t.share_id
				? ['cancel']
				: android
					? ['accept', 'reject']
					: ['accept', 'accept_to', 'reject'];
		case 'active':
			return ['pause', 'cancel'];
		case 'paused':
			return ['resume', 'cancel'];
		case 'done':
			if (!local) return [];
			return out ? ['open', ...reveal] : ['open', ...reveal, 'save_as'];
		default:
			// An outgoing file is still on disk after a failure or cancel.
			return out && local && t.state === 'cancelled' ? ['open', ...reveal] : [];
	}
}

/** The state as text; null while bytes flow (progress shows instead). */
export function statusKey(t: Transfer): MessageKey | null {
	const out = t.direction === 'outgoing';
	switch (t.state) {
		case 'pending':
			return out || t.share_id ? 'files.waiting_peer' : 'files.waiting_accept';
		case 'active':
			return null;
		case 'paused':
			return 'files.paused';
		case 'done':
			return out ? 'files.sent' : 'files.received';
		case 'failed':
			return 'files.failed';
		case 'cancelled':
			return 'files.cancelled';
	}
}

const IMAGE_EXT = /\.(png|jpe?g|gif|webp|bmp|svg|heic|avif)$/i;

/** Icon by MIME type, or by extension when the type is unknown. */
export function iconFor(name: string, mime: string | null = null): IconName {
	if (mime?.startsWith('image/') || (!mime && IMAGE_EXT.test(name))) return 'image';
	return 'file';
}

export const fileIcon = (t: Transfer): IconName => iconFor(t.file_name, t.mime);
