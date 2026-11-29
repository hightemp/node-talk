// The app's store instance. Inside Tauri it talks to the core; in a plain
// browser (`pnpm dev:ui`) it runs on the in-memory demo backend.
import { tauriBackend, type Backend } from '#lib/ipc/backend.ts';
import {
	bulkMessages,
	createMockBackend,
	makeMessage,
	makePeer,
	makeTransfer
} from '#lib/ipc/mock.ts';
import { createStores, type Stores } from './index.svelte.ts';

export const isTauri = (): boolean =>
	typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

const DEMO_PICTURE =
	'data:image/svg+xml;utf8,' +
	encodeURIComponent(
		'<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 16 9">' +
			'<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1">' +
			'<stop offset="0" stop-color="#2b1055"/><stop offset=".55" stop-color="#d4418e"/>' +
			'<stop offset="1" stop-color="#ff9a44"/></linearGradient></defs>' +
			'<rect width="16" height="9" fill="url(#s)"/><circle cx="8" cy="6.2" r="1.6" fill="#ffd36e"/>' +
			'<rect y="6.6" width="16" height="2.4" fill="#1b1340" opacity=".85"/></svg>'
	);

const demoFlag = (name: string) =>
	typeof location !== 'undefined' && new URLSearchParams(location.search).has(name);

const demoCount = (name: string) =>
	typeof location === 'undefined'
		? 0
		: Math.min(
				1_000_000,
				Math.max(0, Number(new URLSearchParams(location.search).get(name)) || 0)
			);

function demoBackend(): Backend {
	const now = Math.floor(Date.now() / 1000);
	const dmitry = makePeer({
		id: 'dmitry',
		nickname: 'Дмитрий',
		online: true,
		trust: 'unknown',
		last_ip: '192.168.1.23',
		pubkey: 'demo'
	});
	const backend = createMockBackend({
		peers: [
			makePeer({
				id: 'alice',
				nickname: 'alice@laptop',
				display_name: 'Alice',
				online: true,
				connected: true,
				pinned: true,
				// NodeTalk 1.0 on both sides: every v2 feature is usable.
				pubkey: 'demo-alice',
				proto_max: 2,
				encrypted: true,
				caps: ['noise', 'reply', 'edit', 'delete', 'react', 'md'],
				shared_caps: ['noise', 'reply', 'edit', 'delete', 'react', 'md'],
				platform: 'macos'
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
			dmitry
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
				status: 'read',
				reactions: [
					{ msg_id: 'demo-thanks', author: 'alice', emoji: '❤️', ts: now - 530 },
					{ msg_id: 'demo-thanks', author: 'alice', emoji: '🎉', ts: now - 529 }
				]
			}),
			makeMessage({
				id: 'demo-f1',
				peer_id: 'alice',
				direction: 'incoming',
				kind: 'file',
				body: '📎 Q3 report.pdf',
				ts: now - 500
			}),
			makeMessage({
				id: 'demo-f4',
				peer_id: 'alice',
				direction: 'incoming',
				kind: 'file',
				body: '📎 sunset.jpg',
				ts: now - 400
			}),
			makeMessage({
				id: 'demo-f2',
				peer_id: 'alice',
				kind: 'file',
				body: '📎 holiday.mov',
				ts: now - 300
			}),
			makeMessage({
				id: 'demo-f3',
				peer_id: 'alice',
				direction: 'incoming',
				kind: 'file',
				body: '📎 photos.zip',
				ts: now - 120
			}),
			makeMessage({
				peer_id: 'alice',
				direction: 'incoming',
				format: 'markdown',
				body: 'The fix is **one line** — see `parse()`:\n```rust\nlet port: u16 = value.trim().parse()?;\n```\n> works with 0.1.x too',
				ts: now - 90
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
			}),
			// T-1302: `?bulk=100000` gives bob a long history to scroll.
			...bulkMessages('bob', demoCount('bulk'), now - 7200)
		],
		transfers: [
			makeTransfer({
				id: 'demo-x4',
				peer_id: 'alice',
				message_id: 'demo-f4',
				started_at: now - 400,
				file_name: 'sunset.jpg',
				mime: 'image/jpeg',
				file_size: 1_843_200,
				bytes_done: 1_843_200,
				state: 'done',
				has_thumb: true,
				width: 1600,
				height: 900
			}),
			makeTransfer({
				id: 'demo-x1',
				peer_id: 'alice',
				message_id: 'demo-f1',
				started_at: now - 500,
				file_name: 'Q3 report.pdf',
				mime: 'application/pdf',
				file_size: 2_457_600,
				bytes_done: 2_457_600,
				state: 'done'
			}),
			makeTransfer({
				id: 'demo-x2',
				peer_id: 'alice',
				message_id: 'demo-f2',
				started_at: now - 300,
				direction: 'outgoing',
				file_name: 'holiday.mov',
				file_size: 734_003_200,
				bytes_done: 291_000_000,
				state: 'paused'
			}),
			makeTransfer({
				id: 'demo-x3',
				peer_id: 'alice',
				message_id: 'demo-f3',
				started_at: now - 120,
				file_name: 'photos.zip',
				file_size: 48_234_496,
				state: 'pending',
				caption: 'From the weekend'
			})
		],
		events: [
			{
				id: 6,
				ts: now - 120,
				level: 'info',
				kind: 'file_offered',
				peer_id: 'alice',
				text: 'photos.zip'
			},
			{
				id: 5,
				ts: now - 300,
				level: 'info',
				kind: 'file_paused',
				peer_id: 'alice',
				text: 'holiday.mov'
			},
			{
				id: 4,
				ts: now - 500,
				level: 'info',
				kind: 'file_completed',
				peer_id: 'alice',
				text: 'Q3 report.pdf'
			},
			{
				id: 3,
				ts: now - 1800,
				level: 'error',
				kind: 'file_failed',
				peer_id: 'bob',
				text: 'Integrity check failed: backup.tar'
			},
			{
				id: 2,
				ts: now - 3600,
				level: 'warn',
				kind: 'downgrade_rejected',
				peer_id: 'bob',
				text: null
			},
			{
				id: 1,
				ts: now - 2 * 3600,
				level: 'info',
				kind: 'peer_lost',
				peer_id: 'carol',
				text: null
			}
		],
		unread: { alice: 1 },
		// A drawn "photo" for the image preview and viewer (T-909).
		thumbs: { 'demo-x4': DEMO_PICTURE },
		identity: { nick: 'me@desk' },
		// T-1105: as if a phone app shared a picture and a link.
		...(demoFlag('share')
			? { share: { text: 'https://example.org/trip', uris: ['content://demo/sunset.jpg'] } }
			: {}),
		// Demo knobs for the error states (T-814).
		network: {
			...(demoFlag('discovery-failed')
				? { discovery: { state: 'failed', error: 'Address already in use (os error 98)' } }
				: {}),
			...(demoFlag('downloads-blocked') ? { downloads_writable: false } : {}),
			// T-1005: a second copy of this identity on the network.
			...(demoFlag('identity-conflict') ? { identity_conflicts: ['192.168.1.77:45900'] } : {})
		}
	});
	// Shows the trust prompt (T-809) once the shell has subscribed; not in
	// tests, where a card appearing mid-test would cover what they click,
	// nor with `?calm` (browser E2E and screenshots, T-1303).
	if (import.meta.env.MODE !== 'test' && !demoFlag('calm'))
		setTimeout(
			() => backend.emit({ kind: 'trust_requested', peer: dmitry, reason: 'new' }),
			1000
		);
	return backend;
}

export const app: Stores = createStores(isTauri() ? tauriBackend : demoBackend());
