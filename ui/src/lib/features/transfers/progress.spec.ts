import { describe, expect, it } from 'vitest';
import { makeTransfer } from '#lib/ipc/mock.ts';
import {
	SpeedMeter,
	eta,
	fileActions,
	fileIcon,
	formatBytes,
	formatDuration,
	statusKey
} from './progress.ts';

describe('formatBytes', () => {
	it('uses binary steps with one decimal below 10', () => {
		expect(formatBytes(0, 'en')).toBe('0 B');
		expect(formatBytes(512, 'en')).toBe('512 B');
		expect(formatBytes(1536, 'en')).toBe('1.5 kB');
		expect(formatBytes(20 * 1024 * 1024, 'en')).toBe('20 MB');
		expect(formatBytes(3.25 * 1024 ** 3, 'en')).toBe('3.3 GB');
		expect(formatBytes(1536, 'ru')).toMatch(/^1,5\sкБ$/);
	});
});

describe('formatDuration', () => {
	it('rounds to the two largest units', () => {
		expect(formatDuration(0.4, 'en')).toBe('1 sec');
		expect(formatDuration(42, 'en')).toBe('42 sec');
		expect(formatDuration(125, 'en')).toBe('2 min 5 sec');
		expect(formatDuration(3 * 3600 + 20 * 60 + 9, 'en')).toBe('3 hr 20 min');
		expect(formatDuration(120, 'en')).toBe('2 min');
	});
});

describe('SpeedMeter', () => {
	it('smooths the rate and forgets stalled transfers', () => {
		const m = new SpeedMeter(1000);
		expect(m.sample('x', 0, 0)).toBeNull();
		const r1 = m.sample('x', 1000, 1000)!;
		expect(r1).toBeGreaterThan(0);
		expect(r1).toBeLessThanOrEqual(1000);
		let r = r1;
		for (let s = 2; s <= 10; s++) r = m.sample('x', s * 1000, s * 1000)!;
		expect(r).toBeCloseTo(1000, -1);
		expect(m.rate('x')).toBe(r);
		// Same bytes reported again within the same millisecond: no change.
		expect(m.sample('x', 10_000, 10_000)).toBe(r);
		m.forget('x');
		expect(m.rate('x')).toBeNull();
	});

	it('restarts after bytes go backwards (resume from a checkpoint)', () => {
		const m = new SpeedMeter();
		m.sample('x', 5000, 0);
		expect(m.sample('x', 100, 1000)).toBeNull();
	});
});

describe('eta', () => {
	it('needs a positive rate', () => {
		const t = makeTransfer({ id: 'a', file_size: 10_000, bytes_done: 4000 });
		expect(eta(t, 1000)).toBe(6);
		expect(eta(t, 0)).toBeNull();
		expect(eta(t, null)).toBeNull();
	});
});

describe('fileActions and statusKey', () => {
	it('has no folder choice and no "show" for sent files on Android (T-1104)', () => {
		const pending = t({ id: '1', direction: 'incoming', state: 'pending' });
		expect(fileActions(pending, true)).toEqual(['accept', 'reject']);
		expect(fileActions(t({ id: '2', direction: 'incoming', state: 'done' }), true)).toEqual([
			'open',
			'reveal',
			'save_as'
		]);
		expect(fileActions(t({ id: '3', direction: 'outgoing', state: 'done' }), true)).toEqual([
			'open'
		]);
	});

	const t = (o: Parameters<typeof makeTransfer>[0]) => makeTransfer(o);

	it('share transfers are accepted by themselves: only cancel while waiting', () => {
		const share = { share_id: 's', share_path: 'docs/a.txt' };
		const incoming = t({ id: 's1', direction: 'incoming', state: 'pending', ...share });
		expect(fileActions(incoming)).toEqual(['cancel']);
		expect(fileActions(incoming, true)).toEqual(['cancel']);
		expect(statusKey(incoming)).toBe('files.waiting_peer');
		expect(
			fileActions(t({ id: 's2', direction: 'outgoing', state: 'pending', ...share }))
		).toEqual(['cancel']);
	});

	it('a copy between two peers has no local file to open', () => {
		const relay = {
			share_id: 's',
			share_path: 'a.txt',
			local_path: '',
			direction: 'outgoing' as const
		};
		expect(fileActions(t({ id: 'r1', state: 'done', ...relay }))).toEqual([]);
		expect(fileActions(t({ id: 'r2', state: 'cancelled', ...relay }))).toEqual([]);
		expect(fileActions(t({ id: 'r3', state: 'active', ...relay }))).toEqual([
			'pause',
			'cancel'
		]);
	});

	it('offers the right buttons per state and direction', () => {
		expect(fileActions(t({ id: '1', direction: 'incoming', state: 'pending' }))).toEqual([
			'accept',
			'accept_to',
			'reject'
		]);
		expect(fileActions(t({ id: '2', direction: 'outgoing', state: 'pending' }))).toEqual([
			'cancel'
		]);
		expect(fileActions(t({ id: '3', state: 'active' }))).toEqual(['pause', 'cancel']);
		expect(fileActions(t({ id: '4', state: 'paused' }))).toEqual(['resume', 'cancel']);
		expect(fileActions(t({ id: '5', direction: 'incoming', state: 'done' }))).toEqual([
			'open',
			'reveal',
			'save_as'
		]);
		expect(fileActions(t({ id: '6', direction: 'outgoing', state: 'done' }))).toEqual([
			'open',
			'reveal'
		]);
		expect(fileActions(t({ id: '7', state: 'failed' }))).toEqual([]);
		expect(fileActions(t({ id: '8', direction: 'outgoing', state: 'cancelled' }))).toEqual([
			'open',
			'reveal'
		]);
	});

	it('names the state, except while bytes flow', () => {
		expect(statusKey(t({ id: '1', direction: 'incoming', state: 'pending' }))).toBe(
			'files.waiting_accept'
		);
		expect(statusKey(t({ id: '2', direction: 'outgoing', state: 'pending' }))).toBe(
			'files.waiting_peer'
		);
		expect(statusKey(t({ id: '3', state: 'active' }))).toBeNull();
		expect(statusKey(t({ id: '4', state: 'paused' }))).toBe('files.paused');
		expect(statusKey(t({ id: '5', direction: 'incoming', state: 'done' }))).toBe(
			'files.received'
		);
		expect(statusKey(t({ id: '6', direction: 'outgoing', state: 'done' }))).toBe('files.sent');
		expect(statusKey(t({ id: '7', state: 'failed' }))).toBe('files.failed');
		expect(statusKey(t({ id: '8', state: 'cancelled' }))).toBe('files.cancelled');
	});

	it('picks an icon from the MIME type or the extension', () => {
		expect(fileIcon(t({ id: '1', mime: 'image/png' }))).toBe('image');
		expect(fileIcon(t({ id: '2', mime: null, file_name: 'a.JPG' }))).toBe('image');
		expect(fileIcon(t({ id: '3', mime: 'application/pdf', file_name: 'a.pdf' }))).toBe('file');
	});
});
