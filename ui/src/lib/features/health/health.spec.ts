import { describe, expect, it } from 'vitest';
import { discoveryLabel, ownAddresses } from './health.ts';

describe('health texts', () => {
	it('describes the discovery state', () => {
		expect(discoveryLabel({ state: 'active' })).toBe('Working');
		expect(discoveryLabel({ state: 'disabled' })).toBe('Off for this session');
		expect(discoveryLabel({ state: 'failed', error: 'port busy' })).toBe(
			'Not working: port busy'
		);
	});

	it('pairs own addresses with the TCP port', () => {
		expect(ownAddresses({ addresses: ['10.0.0.2', '192.168.1.5'], tcp_port: 4000 })).toEqual([
			'10.0.0.2:4000',
			'192.168.1.5:4000'
		]);
		expect(ownAddresses({ addresses: [], tcp_port: 4000 })).toEqual([]);
	});
});
