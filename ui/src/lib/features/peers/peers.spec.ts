import { describe, expect, it, vi } from 'vitest';
import { makePeer } from '#lib/ipc/mock.ts';
import {
	capLabels,
	filterPeers,
	isEncrypted,
	peerAddress,
	peerMenu,
	presenceLines,
	relativeTime,
	safetyRows,
	supports,
	unsupportedReason,
	type PeerActions
} from './peers.ts';

const peers = [
	makePeer({ id: 'a', nickname: 'alice', online: true, last_ip: '10.0.0.5' }),
	makePeer({ id: 'b', nickname: 'bob', display_name: 'Robert' }),
	makePeer({ id: 'c', nickname: 'carol', trust: 'blocked' }),
	makePeer({ id: 'd', nickname: 'dave', trust: 'unknown' })
];
const unread = (id: string) => (id === 'b' ? 3 : 0);
const ids = (list: { id: string }[]) => list.map((p) => p.id);

describe('filterPeers', () => {
	it('hides blocked peers except under the blocked filter', () => {
		expect(ids(filterPeers(peers, '', 'all', unread))).toEqual(['a', 'b', 'd']);
		expect(ids(filterPeers(peers, '', 'blocked', unread))).toEqual(['c']);
		expect(ids(filterPeers(peers, '', 'online', unread))).toEqual(['a']);
		expect(ids(filterPeers(peers, '', 'unread', unread))).toEqual(['b']);
	});

	it('searches display name, nickname and IP', () => {
		expect(ids(filterPeers(peers, 'rob', 'all', unread))).toEqual(['b']);
		expect(ids(filterPeers(peers, 'BOB', 'all', unread))).toEqual(['b']);
		expect(ids(filterPeers(peers, '10.0.0', 'all', unread))).toEqual(['a']);
		expect(ids(filterPeers(peers, 'zzz', 'all', unread))).toEqual([]);
	});
});

describe('presence', () => {
	it('formats relative times', () => {
		expect(relativeTime(1000, 1030, 'en')).toBe('now');
		expect(relativeTime(1000, 1000 + 5 * 60, 'en')).toBe('5 minutes ago');
		expect(relativeTime(1000, 1000 + 3 * 3600, 'en')).toBe('3 hours ago');
		expect(relativeTime(1000, 1000 + 86400, 'en')).toBe('yesterday');
		expect(relativeTime(1000, 1000 + 5 * 60, 'ru')).toBe('5 минут назад');
	});

	it('describes a peer for the online-dot tooltip', () => {
		const now = 1_736_900_000 + 120;
		expect(
			presenceLines(
				makePeer({
					id: 'a',
					nickname: 'a',
					online: true,
					platform: 'linux',
					app_version: '0.1.9'
				}),
				now,
				'en'
			)
		).toEqual([
			'Online',
			'192.168.1.10:45823',
			'Version 0.1.9',
			'linux',
			'Protocol v1, not encrypted'
		]);
		const v2 = makePeer({
			id: 'b',
			nickname: 'b',
			proto_max: 2,
			pubkey: 'ab',
			app_version: null
		});
		expect(presenceLines(v2, now, 'en')).toEqual([
			'Last seen 2 minutes ago',
			'192.168.1.10:45823',
			'Protocol v2, encrypted'
		]);
		expect(
			presenceLines(
				makePeer({
					id: 'c',
					nickname: 'c',
					last_seen: null,
					last_ip: null,
					app_version: null
				}),
				now,
				'en'
			)
		).toEqual(['Never seen', 'Protocol v1, not encrypted']);
	});
});

describe('peerMenu', () => {
	const spies = () => ({
		rename: vi.fn(),
		setPinned: vi.fn(),
		setMuted: vi.fn(),
		copySafetyCode: vi.fn(),
		setTrust: vi.fn(),
		remove: vi.fn()
	});
	const actions = (): PeerActions => spies();
	const labels = (entries: ReturnType<typeof peerMenu>) =>
		entries.map((e) => ('separator' in e ? '—' : e.label));

	it('offers the actions that fit the peer state', () => {
		const a = spies();
		const menu = peerMenu(peers[0], a);
		expect(labels(menu)).toEqual([
			'Rename…',
			'Pin',
			'Mute',
			'Copy safety code',
			'—',
			'Revoke trust',
			'Block',
			'Remove…'
		]);
		const copy = menu.find((e) => !('separator' in e) && e.id === 'copy-safety');
		expect(copy && !('separator' in copy) && copy.disabled).toBe(true); // v1: no key
		for (const e of menu) if (!('separator' in e)) e.onSelect();
		expect(a.setPinned).toHaveBeenCalledWith(peers[0], true);
		expect(a.setMuted).toHaveBeenCalledWith(peers[0], true);
		expect(a.setTrust).toHaveBeenCalledWith(peers[0], 'unknown');
		expect(a.setTrust).toHaveBeenCalledWith(peers[0], 'blocked');
		expect(a.remove).toHaveBeenCalledWith(peers[0]);
	});

	it('switches labels for pinned, muted, unknown and blocked peers', () => {
		const p = makePeer({
			id: 'x',
			nickname: 'x',
			pinned: true,
			muted: true,
			trust: 'unknown',
			pubkey: 'k'
		});
		expect(labels(peerMenu(p, actions()))).toContain('Unpin');
		expect(labels(peerMenu(p, actions()))).toContain('Unmute');
		expect(labels(peerMenu(p, actions()))).toContain('Trust');
		expect(labels(peerMenu({ ...p, trust: 'blocked' }, actions()))).toEqual(
			expect.arrayContaining(['Unblock'])
		);
		expect(labels(peerMenu({ ...p, trust: 'blocked' }, actions()))).not.toContain('Trust');
	});
});

describe('peerAddress', () => {
	it('formats v4, v6 and missing parts', () => {
		expect(peerAddress({ last_ip: '10.0.0.1', last_port: 4000 })).toBe('10.0.0.1:4000');
		expect(peerAddress({ last_ip: 'fe80::1', last_port: 4000 })).toBe('[fe80::1]:4000');
		expect(peerAddress({ last_ip: 'fe80::1', last_port: null })).toBe('fe80::1');
		expect(peerAddress({ last_ip: null, last_port: 4000 })).toBeNull();
	});
});

describe('safetyRows', () => {
	it('groups the code by three', () => {
		expect(safetyRows('1 2 3 4 5 6 7')).toEqual(['1 2 3', '4 5 6', '7']);
		expect(safetyRows(' ')).toEqual([]);
	});
});

describe('isEncrypted', () => {
	it('follows the live session, else the bound key', () => {
		const keyed = { pubkey: 'k', proto_max: 2 };
		expect(isEncrypted({ ...keyed, connected: true, encrypted: true })).toBe(true);
		expect(isEncrypted({ ...keyed, connected: true, encrypted: false })).toBe(false);
		expect(isEncrypted({ ...keyed, connected: false, encrypted: false })).toBe(true);
		expect(
			isEncrypted({ pubkey: null, proto_max: 1, connected: false, encrypted: false })
		).toBe(false);
	});
});

describe('capabilities (T-904)', () => {
	const base = {
		caps: [] as string[],
		connected: true,
		encrypted: true,
		pubkey: 'k',
		proto_max: 2
	};

	it('uses shared caps only', () => {
		expect(supports({ shared_caps: ['noise', 'reply'] }, 'reply')).toBe(true);
		expect(supports({ shared_caps: ['noise'] }, 'reply')).toBe(false);
	});

	it('explains why a feature is missing', () => {
		expect(
			unsupportedReason({ ...base, shared_caps: ['reply'], caps: ['reply'] }, 'reply')
		).toBeNull();
		expect(
			unsupportedReason(
				{ ...base, encrypted: false, shared_caps: [], caps: ['reply'] },
				'reply'
			)
		).toMatch(/encrypted connection/);
		expect(unsupportedReason({ ...base, shared_caps: [] }, 'reply')).toMatch(/version/);
		expect(unsupportedReason({ ...base, shared_caps: [], caps: ['reply'] }, 'reply')).toBe(
			'Not available in this version'
		);
	});

	it('names known capabilities', () => {
		expect(capLabels(['noise', 'future', 'reply'])).toEqual(['Encryption', 'Replies']);
	});
});
