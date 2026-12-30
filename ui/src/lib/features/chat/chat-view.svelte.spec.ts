import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import {
	createMockBackend,
	makeMessage,
	makePeer,
	makeTransfer,
	type MockBackend
} from '#lib/ipc/mock.ts';
import { createStores, type Stores } from '#lib/stores/index.svelte.ts';
import ChatView from './ChatView.svelte';
import { fakeCameras } from '#lib/features/camera/__fixtures__/fake-cameras.ts';

const NOW = Math.floor(Date.now() / 1000);

describe('ChatView', () => {
	let backend: MockBackend;
	let stores: Stores;
	const sizing = document.createElement('style');
	sizing.textContent = '.chat { block-size: 600px !important; }';
	document.head.append(sizing);

	beforeEach(async () => {
		await page.viewport(900, 700);
		backend = createMockBackend({
			peers: [
				makePeer({ id: 'a', nickname: 'alice', online: true, connected: true }),
				makePeer({ id: 'o', nickname: 'olga', online: false, connected: false }),
				makePeer({ id: 'u', nickname: 'ursula', trust: 'unknown', online: true })
			],
			messages: [
				makeMessage({
					id: 'm1',
					peer_id: 'a',
					ts: NOW - 60,
					direction: 'incoming',
					body: 'Lunch at 1?'
				}),
				makeMessage({
					id: 'f1',
					peer_id: 'a',
					ts: NOW - 50,
					direction: 'incoming',
					kind: 'file',
					body: '📎 plan.pdf (2048 bytes)'
				}),
				makeMessage({
					id: 'f2',
					peer_id: 'a',
					ts: NOW - 40,
					direction: 'incoming',
					kind: 'file',
					body: '📎 photo.jpg (300 bytes)'
				})
			],
			transfers: [
				makeTransfer({
					id: 'x1',
					peer_id: 'a',
					message_id: 'f1',
					state: 'pending',
					file_name: 'plan.pdf',
					file_size: 2048
				}),
				makeTransfer({
					id: 'x2',
					peer_id: 'a',
					message_id: 'f2',
					state: 'done',
					file_name: 'photo.jpg',
					file_size: 300,
					bytes_done: 300
				})
			],
			drafts: [{ peer_id: 'o', body: 'saved draft', reply_to: null, updated_at: 0 }]
		});
		stores = createStores(backend);
		await stores.start();
	});

	afterEach(() => stores.stop());

	const view = (id: string, props: Record<string, unknown> = {}) =>
		render(ChatView, { peer: stores.peers.get(id)!, stores, ...props });

	it('sends with Enter, adds a line with Shift+Enter and clears the draft', async () => {
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.click();
		await userEvent.keyboard('Hello{Shift>}{Enter}{/Shift}there{Enter}');
		await expect.element(page.getByText(/Hello\s+there/)).toBeVisible();
		await expect.element(box).toHaveValue('');
		expect(backend.calls.setTyping?.[0]).toEqual(['a', true]);
		expect(backend.calls.saveDraft?.at(-1)).toEqual(['a', '', null]);
	});

	it('shows file cards with live state and their actions (T-805)', async () => {
		const pickFolder = vi.fn(() => Promise.resolve('/picked'));
		const pickSavePath = vi.fn((name: string) => Promise.resolve(`/saved/${name}`));
		await view('a', { pickFolder, pickSavePath });
		const offer = page.getByRole('group', { name: 'File plan.pdf, 2 kB' });
		await expect.element(offer).toBeVisible();
		await offer.getByRole('button', { name: 'Save to…' }).click();
		await vi.waitFor(() => expect(backend.calls.acceptFile).toEqual([['x1', '/picked']]));
		await expect.element(offer.getByRole('button', { name: 'Pause' })).toBeVisible();
		backend.emit({
			kind: 'transfer_updated',
			transfer: { ...stores.transfers.get('x1')!, bytes_done: 1024 }
		});
		await expect.element(offer.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '50');

		await page.getByText('photo.jpg').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Show in folder' }).click();
		expect(backend.calls.revealTransfer).toEqual([['x2']]);
		await page.getByText('photo.jpg').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Save as…' }).click();
		await vi.waitFor(() =>
			expect(backend.calls.saveTransferAs).toEqual([['x2', '/saved/photo.jpg']])
		);
		expect(pickSavePath).toHaveBeenCalledWith('photo.jpg');
		await page.getByText('photo.jpg').click({ button: 'right' });
		expect(page.getByRole('menuitem', { name: 'Copy text' }).query()).toBeNull();
		await expect.element(page.getByRole('menuitem', { name: 'Copy file name' })).toBeVisible();
	});

	it('replies with a reference and shows the quote (T-905)', async () => {
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Reply' }).click();
		await expect.element(page.getByText('Replying to alice')).toBeVisible();
		await page.getByRole('textbox', { name: 'Message to alice' }).fill('Sure');
		await page.getByRole('button', { name: 'Send' }).click();
		// The core decides between a v2 reference and a v1 quote line.
		await vi.waitFor(() => expect(backend.calls.sendText).toEqual([['a', 'Sure', 'm1']]));
		expect(stores.chats.messages('a').at(-1)?.body).toBe('Sure');
		expect(page.getByText('Replying to alice').query()).toBeNull();
		const quote = page.getByRole('button', { name: 'Go to the message from alice' });
		await expect.element(quote).toBeVisible();
		expect(quote.element().textContent).toMatch(/Lunch at 1\?/);
		const spy = vi.spyOn(stores.chats, 'reveal');
		await quote.click();
		expect(spy).toHaveBeenCalledWith('a', 'm1');
	});

	it('marks a quote whose original is not loaded (T-905)', async () => {
		await view('a');
		await expect.element(page.getByText('Lunch at 1?')).toBeVisible();
		// Arrives after the chat is open, next to the first message.
		backend.emit({
			kind: 'message_upserted',
			message: makeMessage({
				id: 'r1',
				peer_id: 'a',
				ts: NOW - 55,
				body: 'answer',
				reply_to: 'gone'
			})
		});
		await expect.element(page.getByText('Original message is not available')).toBeVisible();
	});

	it('restores the draft and hints at the offline queue', async () => {
		await view('o');
		await expect
			.element(page.getByRole('textbox', { name: 'Message to olga' }))
			.toHaveValue('saved draft');
		await expect.element(page.getByText(/olga is offline/)).toBeVisible();
		await expect.element(page.getByText('Last seen', { exact: false })).toBeVisible();
	});

	it('locks the composer until the peer is trusted', async () => {
		await view('u');
		expect(page.getByRole('textbox').query()).toBeNull();
		await page.getByRole('button', { name: 'Trust' }).click();
		await vi.waitFor(() => expect(backend.calls.setTrust).toEqual([['u', 'trusted']]));
	});

	it('inserts emoji and attaches files', async () => {
		const pickFiles = vi.fn(() => Promise.resolve(['/tmp/a.txt', '/tmp/b.png']));
		await view('a', { pickFiles });
		await page.getByRole('button', { name: 'Emoji' }).click();
		// T-1403: the full set, searched by name (fetched from static/emoji).
		await page.getByRole('searchbox', { name: 'Search emoji' }).fill('thumbs up');
		await page.getByRole('button', { name: 'thumbs up', exact: true }).click();
		await expect
			.element(page.getByRole('textbox', { name: 'Message to alice' }))
			.toHaveValue('👍');
		await page.getByRole('button', { name: 'Attach files' }).click();
		// T-806: picked files go through the preview first.
		const preview = page.getByRole('dialog', { name: 'Send 2 files to alice' });
		await expect.element(preview).toBeVisible();
		await expect.element(preview.getByText('b.png')).toBeVisible();
		await preview.getByRole('button', { name: 'Remove b.png' }).click();
		await expect
			.element(page.getByRole('dialog', { name: 'Send 1 file to alice' }))
			.toBeVisible();
		await page.getByRole('textbox', { name: 'Caption' }).fill('the notes');
		await page.getByRole('button', { name: 'Send', exact: true }).last().click();
		await vi.waitFor(() =>
			expect(
				stores.transfers.list
					.filter((t) => t.direction === 'outgoing')
					.map((t) => t.local_path)
			).toEqual(['/tmp/a.txt'])
		);
		await vi.waitFor(() => expect(stores.chats.messages('a').at(-1)?.body).toBe('the notes'));
		expect(page.getByRole('dialog').query()).toBeNull();
	});

	it('attaches a photo from the camera (T-1402)', async () => {
		const pickFiles = vi.fn(() => Promise.resolve(['/tmp/a.txt']));
		await view('a', { pickFiles, cameraDevices: fakeCameras(['Front']).devices });
		await page.getByRole('button', { name: 'Attach files' }).click();
		await page.getByRole('menuitem', { name: 'Take photo' }).click();
		const camera = page.getByRole('dialog', { name: 'Take a photo' });
		await camera.getByRole('button', { name: 'Take photo' }).click();
		await camera.getByRole('button', { name: 'Use photo' }).click();
		const preview = page.getByRole('dialog', { name: 'Send 1 file to alice' });
		await expect.element(preview).toBeVisible();
		await expect.element(preview.getByText(/^photo-\d{8}-\d{6}\.jpg$/)).toBeVisible();
		expect(backend.calls.stageFile?.[0]?.[0]).toMatch(/^photo-.*\.jpg$/);
	});

	it('keeps the plain attach button without a camera', async () => {
		const pickFiles = vi.fn(() => Promise.resolve([]));
		await view('a', { pickFiles, cameraDevices: fakeCameras([]).devices });
		await page.getByRole('button', { name: 'Attach files' }).click();
		await vi.waitFor(() => expect(pickFiles).toHaveBeenCalled());
		expect(page.getByRole('menuitem').query()).toBeNull();
	});

	it('stages pasted files into the preview (T-806)', async () => {
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.click();
		const dt = new DataTransfer();
		dt.items.add(new File([new Uint8Array([9])], 'image.png', { type: 'image/png' }));
		const e = new ClipboardEvent('paste', {
			bubbles: true,
			cancelable: true,
			clipboardData: dt
		});
		box.element().dispatchEvent(e);
		expect(e.defaultPrevented).toBe(true);
		await expect
			.element(page.getByRole('dialog', { name: 'Send 1 file to alice' }))
			.toBeVisible();
		expect(backend.calls.stageFile?.[0][0]).toBe('image.png');
		await page.getByRole('button', { name: 'Cancel' }).click();
		expect(stores.outbox.files).toHaveLength(0);
	});

	it('shows the header with presence, encryption and typing', async () => {
		await view('a');
		await expect.element(page.getByRole('heading', { name: 'alice' })).toBeVisible();
		await expect.element(page.getByText('Open connection')).toBeVisible();
		backend.emit({ kind: 'typing', peer_id: 'a', active: true });
		await expect.element(page.getByText('typing…')).toBeVisible();
	});

	it('blocks sending over the length limit', async () => {
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.fill('x'.repeat(16_001));
		await expect.element(page.getByText('1 character over the limit')).toBeVisible();
		await expect.element(page.getByRole('button', { name: 'Send' })).toBeDisabled();
	});

	it('searches in the chat from the header and marks the hit (T-811)', async () => {
		await view('a');
		await page.getByRole('button', { name: 'Search in chat' }).click();
		const box = page.getByRole('searchbox', { name: 'Search in chat' });
		await expect.element(box).toHaveFocus();
		await userEvent.keyboard('lunch');
		await expect.element(page.getByText('1 of 1')).toBeVisible();
		await vi.waitFor(() =>
			expect(document.querySelector('[data-msg-id="m1"]')?.classList).toContain('focused')
		);
		await vi.waitFor(() => expect(CSS.highlights.get('nt-search-current')?.size).toBe(1));
		await page.getByRole('button', { name: 'Close search' }).click();
		await expect.element(box).not.toBeInTheDocument();
		expect(document.querySelector('.focused')).toBeNull();
	});

	it('opens or refocuses the search on request and jumps to a focused message', async () => {
		const { rerender } = await view('a', { searchRequest: 0 });
		await rerender({ searchRequest: 1 });
		await expect.element(page.getByRole('searchbox', { name: 'Search in chat' })).toHaveFocus();
		await rerender({ focus: { msgId: 'm1' } });
		await vi.waitFor(() =>
			expect(document.querySelector('[data-msg-id="m1"]')?.classList).toContain('focused')
		);
	});

	it('opens the peer card from the header and toggles its tabs (T-815)', async () => {
		await view('a');
		await page.getByRole('button', { name: 'Peer info' }).click();
		const panel = page.getByRole('complementary', { name: 'Peer info' });
		await expect.element(panel).toBeVisible();
		await expect
			.element(page.getByRole('button', { name: 'Peer info' }))
			.toHaveAttribute('aria-pressed', 'true');
		await page.getByRole('button', { name: 'Shared files' }).click();
		await expect.element(panel.getByText('photo.jpg')).toBeVisible();
		await page.getByRole('button', { name: 'Shared files' }).click();
		await expect.element(panel).not.toBeInTheDocument();
	});

	it('explains a refused downgrade and can allow it (T-903)', async () => {
		backend.emit({
			kind: 'peer_updated',
			peer: { ...stores.peers.get('a')!, pubkey: 'k', proto_max: 2, downgrade_rejected: true }
		});
		await view('a');
		const banner = page.getByRole('alert');
		await expect
			.element(banner.getByText('alice tried to connect without encryption'))
			.toBeVisible();
		await banner.getByRole('button', { name: 'Allow unencrypted connection' }).click();
		expect(backend.calls.setAllowDowngrade).toEqual([['a', true]]);
	});

	it('shows the lock from the live session (T-903)', async () => {
		backend.emit({
			kind: 'peer_updated',
			peer: { ...stores.peers.get('a')!, pubkey: 'k', proto_max: 2, encrypted: false }
		});
		await view('a');
		await expect.element(page.getByText('Open connection')).toBeVisible();
	});

	const makeV2 = () =>
		backend.emit({
			kind: 'peer_updated',
			peer: {
				...stores.peers.get('a')!,
				pubkey: 'k',
				proto_max: 2,
				encrypted: true,
				caps: ['edit', 'delete'],
				shared_caps: ['edit', 'delete']
			}
		});

	async function sendOwn(text: string): Promise<void> {
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.fill(text);
		await userEvent.keyboard('{Enter}');
		await expect.element(page.getByText(text)).toBeVisible();
	}

	it('edits your message from the menu and with ↑ (T-906)', async () => {
		makeV2();
		await view('a');
		await sendOwn('Lunch at 1');
		await page.getByText('Lunch at 1', { exact: true }).click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Edit' }).click();
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await expect.element(box).toHaveValue('Lunch at 1');
		await expect.element(page.getByText('Editing message')).toBeVisible();
		await box.fill('Lunch at 2');
		await userEvent.keyboard('{Enter}');
		await expect.element(page.getByText('Lunch at 2')).toBeVisible();
		await expect.element(page.getByText('edited')).toBeVisible();
		expect(backend.calls.editMessage?.[0]?.[1]).toBe('Lunch at 2');
		await expect.element(box).toHaveValue('');

		// ↑ in an empty field picks the latest own message; Escape cancels.
		await box.click();
		await userEvent.keyboard('{ArrowUp}');
		await expect.element(box).toHaveValue('Lunch at 2');
		await userEvent.keyboard('{Escape}');
		await expect.element(box).toHaveValue('');
		expect(page.getByText('Editing message').query()).toBeNull();
	});

	it('explains why a v1 peer cannot get an edit (T-906)', async () => {
		await view('a');
		await sendOwn('plain');
		await page.getByText('plain', { exact: true }).click({ button: 'right' });
		const item = page.getByRole('menuitem', { name: /Edit/ });
		await expect.element(item).toHaveAttribute('data-disabled');
		await expect.element(item.getByText(/Needs an encrypted connection/)).toBeVisible();
	});

	it('deletes for me or for everyone (T-906)', async () => {
		makeV2();
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Delete…' }).click();
		const dialog = page.getByRole('dialog', { name: 'Delete message?' });
		await expect.element(dialog.getByText(/alice keeps it/)).toBeVisible();
		expect(dialog.getByRole('button', { name: 'Delete for everyone' }).query()).toBeNull();
		await dialog.getByRole('button', { name: 'Delete for me' }).click();
		await expect.element(page.getByText('Lunch at 1?')).not.toBeInTheDocument();
		expect(backend.calls.deleteMessage).toEqual([['m1', false]]);

		await sendOwn('oops');
		await page.getByText('oops', { exact: true }).click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Delete…' }).click();
		await page.getByRole('button', { name: 'Delete for everyone' }).click();
		await expect.element(page.getByText('Message deleted')).toBeVisible();
		// T-1611: an edited message, once deleted, is no longer "edited".
		const gone = stores.chats.messages('a').find((m) => m.deleted_at !== null)!;
		backend.emit({ kind: 'message_upserted', message: { ...gone, edited_at: gone.ts + 1 } });
		await expect.element(page.getByText('Message deleted')).toBeVisible();
		expect(page.getByText('edited', { exact: true }).query()).toBeNull();
	});

	it('adds reactions from the menu and toggles chips (T-907)', async () => {
		backend.emit({
			kind: 'peer_updated',
			peer: {
				...stores.peers.get('a')!,
				pubkey: 'k',
				proto_max: 2,
				encrypted: true,
				caps: ['react'],
				shared_caps: ['react']
			}
		});
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'React…' }).click();
		await page.getByRole('button', { name: 'React with 👍' }).click();
		expect(backend.calls.react).toEqual([['m1', '👍', true]]);
		const chip = page.getByRole('button', { name: /👍 1: You/ });
		await expect.element(chip).toHaveAttribute('aria-pressed', 'true');
		// The picker offers to remove a reaction you already gave.
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'React…' }).click();
		const again = page.getByRole('button', { name: 'Remove 👍' });
		await expect.element(again).toHaveAttribute('aria-pressed', 'true');
		// Any emoji from the full picker (T-1403).
		await page.getByRole('searchbox', { name: 'Search emoji' }).fill('rocket');
		await page.getByRole('button', { name: 'rocket', exact: true }).click();
		expect(backend.calls.react?.[1]).toEqual(['m1', '🚀', true]);
		await expect.element(page.getByRole('button', { name: /🚀 1: You/ })).toBeVisible();
		await chip.click();
		expect(backend.calls.react?.[2]).toEqual(['m1', '👍', false]);
		await expect.element(chip).not.toBeInTheDocument();
	});

	it('disables reactions for a v1 peer with the reason (T-907)', async () => {
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await expect
			.element(page.getByRole('menuitem', { name: /React…/ }))
			.toHaveAttribute('data-disabled');
	});

	it('renders Markdown, can show it as text and copies code (T-908)', async () => {
		const written: string[] = [];
		vi.spyOn(navigator.clipboard, 'writeText').mockImplementation((t: string) => {
			written.push(t);
			return Promise.resolve();
		});
		await view('a');
		const box = page.getByRole('textbox', { name: 'Message to alice' });
		await box.fill('**bold** and `x`');
		await userEvent.keyboard('{Enter}');
		await expect.element(page.getByText('bold', { exact: true })).toBeVisible();
		expect(document.querySelector('.md strong')?.textContent).toBe('bold');

		await page.getByText('bold', { exact: true }).click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Show as text' }).click();
		await expect.element(page.getByText('**bold** and `x`')).toBeVisible();

		await box.fill('```js\nconst a = 1;\n```');
		await userEvent.keyboard('{Enter}');
		await page.getByRole('button', { name: 'Copy code' }).click();
		await vi.waitFor(() => expect(written).toEqual(['const a = 1;']));
		vi.restoreAllMocks();
	});

	it('locks the composer for an outdated peer (T-1003)', async () => {
		backend.emit({ kind: 'peer_updated', peer: { ...stores.peers.get('a')!, outdated: true } });
		await view('a');
		await expect
			.element(page.getByText(/alice runs an outdated NodeTalk \(0\.1\.x\)/))
			.toBeVisible();
		await expect
			.element(page.getByRole('textbox', { name: /Message to/ }))
			.not.toBeInTheDocument();
	});

	it('tells what a v1 peer sees differently (T-1004)', async () => {
		await view('a');
		// Plain v1 session: marked in words in the header.
		await expect.element(page.getByText('Open connection')).toBeVisible();
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Reply' }).click();
		await expect.element(page.getByText('sent as a quote')).toBeVisible();
		await page.getByRole('textbox', { name: 'Message to alice' }).fill('**soon**');
		await expect
			.element(
				page.getByText(
					'alice’s NodeTalk does not show formatting: the marks arrive as plain text.'
				)
			)
			.toBeVisible();
	});

	it('shows none of the v1 hints for a v2 peer (T-1004)', async () => {
		backend.emit({
			kind: 'peer_updated',
			peer: {
				...stores.peers.get('a')!,
				pubkey: 'k',
				proto_max: 2,
				encrypted: true,
				caps: ['reply', 'md'],
				shared_caps: ['reply', 'md']
			}
		});
		await view('a');
		await page.getByText('Lunch at 1?').click({ button: 'right' });
		await page.getByRole('menuitem', { name: 'Reply' }).click();
		await page.getByRole('textbox', { name: 'Message to alice' }).fill('**soon**');
		await expect.element(page.getByText('Replying to alice')).toBeVisible();
		expect(page.getByText('sent as a quote').query()).toBeNull();
		expect(page.getByText(/does not show formatting/).query()).toBeNull();
		expect(page.getByText('Open connection').query()).toBeNull();
	});
});
