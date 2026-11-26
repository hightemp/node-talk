import { describe, expect, it } from 'vitest';
import { makePeer, makeTransfer } from '#lib/ipc/mock.ts';
import { peerDetails, sharedFiles } from './panel.ts';

const NOW = 1_800_000_000;

describe('peerDetails', () => {
	it('lists what is known', () => {
		const p = makePeer({
			id: 'a',
			nickname: 'al',
			last_ip: '10.0.0.2',
			last_port: 4000,
			app_version: '1.0.0',
			platform: 'macos',
			proto_max: 2,
			pubkey: 'k',
			online: false,
			last_seen: NOW - 3600,
			created_at: NOW - 86400 * 30,
			shared_caps: ['noise']
		});
		const rows = peerDetails(p, NOW, 'en');
		expect(rows.map((r) => r.label)).toEqual([
			'panel.address',
			'panel.protocol',
			'panel.features',
			'panel.version',
			'panel.platform',
			'panel.last_seen',
			'panel.first_seen'
		]);
		expect(rows[0].value).toBe('10.0.0.2:4000');
		expect(rows[1].value).toMatch(/v2/);
		expect(rows[2].value).toBe('Encryption');
		expect(rows[4].value).toBe('macOS');
		expect(rows[5].value).toBe('1 hour ago');
	});

	it('skips unknown fields and last seen while online', () => {
		const p = makePeer({
			id: 'b',
			nickname: 'b',
			last_ip: null,
			app_version: null,
			online: true
		});
		expect(peerDetails(p, NOW, 'en').map((r) => r.label)).toEqual([
			'panel.protocol',
			'panel.first_seen'
		]);
	});
});

describe('sharedFiles', () => {
	it('splits images from files, newest first, without failed ones', () => {
		const list = [
			makeTransfer({
				id: '1',
				peer_id: 'a',
				file_name: 'a.png',
				started_at: 1,
				state: 'done'
			}),
			makeTransfer({
				id: '2',
				peer_id: 'a',
				file_name: 'b.pdf',
				started_at: 3,
				state: 'done'
			}),
			makeTransfer({
				id: '3',
				peer_id: 'a',
				file_name: 'c.jpg',
				started_at: 2,
				state: 'active'
			}),
			makeTransfer({ id: '4', peer_id: 'a', file_name: 'd.zip', state: 'failed' }),
			makeTransfer({ id: '5', peer_id: 'z', file_name: 'e.txt', state: 'done' })
		];
		const s = sharedFiles(list, 'a');
		expect(s.images.map((x) => x.id)).toEqual(['3', '1']);
		expect(s.files.map((x) => x.id)).toEqual(['2']);
	});
});
