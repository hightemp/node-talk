// Network field validation (T-812). Mirrors the core's checks in
// `store::settings::validate`, so errors show before a save is attempted.
import type { MessageKey } from '#lib/i18n/index.ts';

export type NetworkField =
	'discovery_port' | 'multicast_port' | 'multicast_group' | 'tcp_port' | 'peer_timeout';

interface Rule {
	key: string;
	fallback: string;
	check: (v: string) => boolean;
	error: MessageKey;
}

const int = (v: string, min: number, max: number) => {
	const s = v.trim();
	if (!/^\d+$/.test(s)) return false;
	const n = Number(s);
	return n >= min && n <= max;
};

function multicast(v: string): boolean {
	const parts = v.trim().split('.');
	if (parts.length !== 4) return false;
	if (!parts.every((p) => /^(0|[1-9]\d{0,2})$/.test(p) && Number(p) <= 255)) return false;
	const first = Number(parts[0]);
	return first >= 224 && first <= 239;
}

export const NETWORK_RULES: Record<NetworkField, Rule> = {
	discovery_port: {
		key: 'net.discovery_port',
		fallback: '45821',
		check: (v) => int(v, 1, 65535),
		error: 'settings.err_port'
	},
	multicast_port: {
		key: 'net.multicast_port',
		fallback: '45822',
		check: (v) => int(v, 1, 65535),
		error: 'settings.err_port'
	},
	multicast_group: {
		key: 'net.multicast_group',
		fallback: '239.255.42.99',
		check: multicast,
		error: 'settings.err_multicast'
	},
	tcp_port: {
		key: 'net.tcp_port',
		fallback: '0',
		check: (v) => int(v, 0, 65535),
		error: 'settings.err_tcp_port'
	},
	peer_timeout: {
		key: 'net.peer_timeout',
		fallback: '20',
		check: (v) => int(v, 5, 600),
		error: 'settings.err_timeout'
	}
};

export const NETWORK_FIELDS = Object.keys(NETWORK_RULES) as NetworkField[];

/** The error message key, or `null` when the value is fine. */
export function validateNetwork(field: NetworkField, value: string): MessageKey | null {
	const rule = NETWORK_RULES[field];
	return rule.check(value) ? null : rule.error;
}

/** Port fields that repeat an earlier port (TCP `0` = auto never clashes). */
export function networkConflicts(
	v: Pick<Record<NetworkField, string>, 'discovery_port' | 'multicast_port' | 'tcp_port'>
): NetworkField[] {
	const seen = new Set<number>();
	const out: NetworkField[] = [];
	for (const f of ['discovery_port', 'multicast_port', 'tcp_port'] as const) {
		const n = Number(v[f].trim());
		if (!n) continue;
		if (seen.has(n)) out.push(f);
		seen.add(n);
	}
	return out;
}
