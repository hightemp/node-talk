// "Add by IP" input validation (T-810). The core parses a Rust
// `SocketAddr`, so hosts must be IP literals and the port is required
// (peers listen on a random port unless configured).

export type AddressResult =
	{ ok: true; address: string } | { ok: false; error: 'empty' | 'host' | 'port' | 'port_range' };

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

function isIpv6(host: string): boolean {
	if (!/^[0-9a-f:.]+$/i.test(host) || !host.includes(':')) return false;
	try {
		new URL(`http://[${host}]/`);
		return true;
	} catch {
		return false;
	}
}

export function parseAddress(input: string): AddressResult {
	const s = input.trim();
	if (!s) return { ok: false, error: 'empty' };
	let host: string;
	let port: string;
	const v6 = /^\[([^\]]+)\](?::(\d*))?$/.exec(s);
	if (v6) {
		[, host, port = ''] = v6;
		if (!isIpv6(host)) return { ok: false, error: 'host' };
	} else if ((s.match(/:/g) ?? []).length > 1) {
		// Bare IPv6 without brackets cannot carry a port.
		return { ok: false, error: isIpv6(s) ? 'port' : 'host' };
	} else {
		[host, port = ''] = s.split(':');
		if (!IPV4.test(host)) return { ok: false, error: 'host' };
	}
	const n = Number(port);
	if (!/^\d+$/.test(port)) return { ok: false, error: 'port' };
	if (n < 1 || n > 65535) return { ok: false, error: 'port_range' };
	return { ok: true, address: v6 ? `[${host}]:${n}` : `${host}:${n}` };
}
