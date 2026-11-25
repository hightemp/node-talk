import { describe, expect, it } from 'vitest';
import { NETWORK_RULES, networkConflicts, validateNetwork } from './validate.ts';

describe('network validation', () => {
	it('checks ports, timeout and the multicast group like the core', () => {
		expect(validateNetwork('discovery_port', '45821')).toBeNull();
		expect(validateNetwork('discovery_port', '0')).toBe('settings.err_port');
		expect(validateNetwork('discovery_port', '65536')).toBe('settings.err_port');
		expect(validateNetwork('discovery_port', '12a')).toBe('settings.err_port');
		expect(validateNetwork('discovery_port', ' 1 ')).toBeNull();
		expect(validateNetwork('tcp_port', '0')).toBeNull();
		expect(validateNetwork('tcp_port', '-1')).toBe('settings.err_tcp_port');
		expect(validateNetwork('peer_timeout', '4')).toBe('settings.err_timeout');
		expect(validateNetwork('peer_timeout', '600')).toBeNull();
		expect(validateNetwork('multicast_group', '239.255.42.99')).toBeNull();
		expect(validateNetwork('multicast_group', '224.0.0.1')).toBeNull();
		expect(validateNetwork('multicast_group', '192.168.0.1')).toBe('settings.err_multicast');
		expect(validateNetwork('multicast_group', '239.256.0.1')).toBe('settings.err_multicast');
		expect(validateNetwork('multicast_group', '239.1.1')).toBe('settings.err_multicast');
		expect(validateNetwork('multicast_group', '239.01.1.1')).toBe('settings.err_multicast');
	});

	it('maps fields to core keys', () => {
		expect(NETWORK_RULES.discovery_port.key).toBe('net.discovery_port');
		expect(NETWORK_RULES.multicast_group.key).toBe('net.multicast_group');
	});

	it('finds port clashes', () => {
		expect(
			networkConflicts({ discovery_port: '45821', multicast_port: '45822', tcp_port: '0' })
		).toEqual([]);
		expect(
			networkConflicts({ discovery_port: '5000', multicast_port: '5000', tcp_port: '5000' })
		).toEqual(['multicast_port', 'tcp_port']);
	});
});
