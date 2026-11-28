// "Share to NodeTalk" (T-1105): which peers a share can go to.
import type { PeerView } from '#lib/ipc/backend.ts';

/** Trusted peers that can receive (not outdated), online first, by name. */
export function shareTargets(peers: PeerView[], query: string): PeerView[] {
	const q = query.trim().toLowerCase();
	return peers
		.filter((p) => p.trust === 'trusted' && !p.outdated)
		.filter(
			(p) =>
				!q ||
				p.nickname.toLowerCase().includes(q) ||
				(p.display_name ?? '').toLowerCase().includes(q)
		)
		.map((p, i) => ({ p, i }))
		.sort((x, y) => Number(y.p.online) - Number(x.p.online) || x.i - y.i)
		.map(({ p }) => p);
}
