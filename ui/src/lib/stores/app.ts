// The app's store instance. Inside Tauri it talks to the core; in a plain
// browser (`pnpm dev:ui`) it runs on the in-memory demo backend.
import { tauriBackend, type Backend } from '#lib/ipc/backend.ts';
import { createMockBackend, makeMessage, makePeer } from '#lib/ipc/mock.ts';
import { createStores, type Stores } from './index.svelte.ts';

export const isTauri = (): boolean =>
	typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

function demoBackend(): Backend {
	const now = Math.floor(Date.now() / 1000);
	return createMockBackend({
		peers: [
			makePeer({
				id: 'alice',
				nickname: 'alice@laptop',
				display_name: 'Alice',
				online: true,
				connected: true,
				pinned: true
			}),
			makePeer({
				id: 'bob',
				nickname: 'bob',
				online: true,
				connected: true,
				proto_max: 2,
				caps: ['noise']
			}),
			makePeer({
				id: 'carol',
				nickname: 'carol-desk',
				online: false,
				app_version: '0.1.9',
				last_seen: now - 2 * 3600
			}),
			makePeer({ id: 'dmitry', nickname: 'Дмитрий', online: false, trust: 'unknown' })
		],
		messages: [
			makeMessage({
				peer_id: 'alice',
				direction: 'incoming',
				body: 'Hi! Did the report arrive?',
				ts: now - 600
			}),
			makeMessage({
				peer_id: 'alice',
				body: 'Yes, thanks — looks great.',
				ts: now - 540,
				status: 'read'
			}),
			makeMessage({
				peer_id: 'alice',
				direction: 'incoming',
				body: 'Lunch at 1?',
				ts: now - 60
			}),
			makeMessage({
				peer_id: 'bob',
				direction: 'incoming',
				body: 'Привет 👋',
				ts: now - 3600
			})
		],
		unread: { alice: 1 },
		identity: { nick: 'me@desk' }
	});
}

export const app: Stores = createStores(isTauri() ? tauriBackend : demoBackend());
