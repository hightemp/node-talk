// Health texts (T-814): discovery state and own "ip:port" addresses.
import { t } from '#lib/i18n/index.ts';
import type { DiscoveryStatus } from '#lib/ipc/bindings.ts';
import type { NetworkStatus } from '#lib/ipc/backend.ts';

export function discoveryLabel(d: DiscoveryStatus): string {
	if (d.state === 'active') return t('health.discovery_active');
	if (d.state === 'disabled') return t('health.discovery_disabled');
	return t('health.discovery_failed', { error: d.error });
}

/** `ip:port` for each own address, as "Add by IP" expects it. */
export function ownAddresses(s: Pick<NetworkStatus, 'addresses' | 'tcp_port'>): string[] {
	// Once each: one IP can sit on two interfaces (T-1106, Android + VPN).
	return [...new Set(s.addresses)].map((a) => `${a}:${s.tcp_port}`);
}
