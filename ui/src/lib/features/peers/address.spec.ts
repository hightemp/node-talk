import { describe, expect, it } from 'vitest';
import { parseAddress } from './address.ts';

describe('parseAddress', () => {
	it('accepts IPv4 and IPv6 socket addresses', () => {
		expect(parseAddress(' 192.168.1.20:45823 ')).toEqual({
			ok: true,
			address: '192.168.1.20:45823'
		});
		expect(parseAddress('[fe80::1]:5000')).toEqual({ ok: true, address: '[fe80::1]:5000' });
		expect(parseAddress('[::1]:1')).toEqual({ ok: true, address: '[::1]:1' });
	});

	it('explains what is wrong', () => {
		expect(parseAddress('')).toEqual({ ok: false, error: 'empty' });
		expect(parseAddress('192.168.1.20')).toEqual({ ok: false, error: 'port' });
		expect(parseAddress('fe80::1')).toEqual({ ok: false, error: 'port' });
		// T-1610: a port that is there but out of range is told apart.
		expect(parseAddress('192.168.1.20:0')).toEqual({ ok: false, error: 'port_range' });
		expect(parseAddress('192.168.1.20:70000')).toEqual({ ok: false, error: 'port_range' });
		expect(parseAddress('192.168.1.20:')).toEqual({ ok: false, error: 'port' });
		expect(parseAddress('192.168.1.300:80')).toEqual({ ok: false, error: 'host' });
		expect(parseAddress('desk.local:80')).toEqual({ ok: false, error: 'host' });
		expect(parseAddress('[zz::1]:80')).toEqual({ ok: false, error: 'host' });
	});
});
