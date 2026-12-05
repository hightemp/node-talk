<script lang="ts">
	// Composer (T-804): auto-grow, configurable send key, length counter,
	// drafts, reply chip, attach, emoji picker, locked without trust and an
	// offline-queue hint.
	import { onMount, untrack } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { Message, PeerView } from '#lib/ipc/backend.ts';
	import type { ChatStore, TransfersStore } from '#lib/stores/index.svelte.ts';
	import { insertText } from '#lib/shell/input-menu.svelte.ts';
	import {
		Button,
		IconButton,
		Menu,
		Popover,
		Textarea,
		detectPlatform,
		toasts,
		type MenuEntry,
		type Platform
	} from '#lib/ui/index.ts';
	import { composerKey, lengthState, looksLikeMarkdown, type SendKey } from './composer.ts';
	import { supports } from '#lib/features/peers/peers.ts';
	import { changeState } from './changes.ts';
	import EmojiPicker from '#lib/features/emoji/EmojiPicker.svelte';
	import CameraDialog from '#lib/features/camera/CameraDialog.svelte';
	import { hasCamera, mediaDevices, type MediaDevicesLike } from '#lib/features/camera/camera.ts';

	interface Props {
		peer: PeerView;
		chats: ChatStore;
		transfers: TransfersStore;
		replyTo?: Message | null;
		/** Your message being edited (T-906); sending saves the edit. */
		editing?: Message | null;
		sendKey?: SendKey;
		platform?: Platform;
		/** Opens a native file picker; the attach button hides without it. */
		pickFiles?: () => Promise<string[]>;
		/** Picked files go here (pre-send preview, T-806) instead of straight out. */
		onfiles?: (paths: string[]) => void;
		/** Files pasted from the clipboard (T-806). */
		onpastefiles?: (files: File[]) => void;
		ontrust?: () => void;
		onunblock?: () => void;
		/** Markdown is on (T-908): warn when the peer will see the source. */
		markdown?: boolean;
		/** Cameras for "Take photo" (T-1402); the item hides without one. */
		cameraDevices?: MediaDevicesLike;
	}

	let {
		peer,
		chats,
		transfers,
		replyTo = $bindable(null),
		editing = $bindable(null),
		sendKey = 'enter',
		platform = detectPlatform(),
		pickFiles,
		onfiles,
		onpastefiles,
		ontrust,
		onunblock,
		markdown = true,
		cameraDevices = mediaDevices()
	}: Props = $props();

	/** Touch screens: open the emoji picker without the keyboard (T-1403). */
	const touch = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
	let cameraReady = $state(false);
	let cameraOpen = $state(false);
	onMount(() => {
		const check = () =>
			void hasCamera(cameraDevices).then((ok) => (cameraReady = ok && !!onpastefiles));
		check();
		const md = cameraDevices as Partial<EventTarget> | undefined;
		md?.addEventListener?.('devicechange', check);
		return () => md?.removeEventListener?.('devicechange', check);
	});
	const attachItems = $derived<MenuEntry[]>([
		{
			id: 'files',
			label: t('composer.attach_files'),
			icon: 'attach',
			onSelect: () => void attach()
		},
		{
			id: 'photo',
			label: t('composer.take_photo'),
			icon: 'camera',
			onSelect: () => (cameraOpen = true)
		}
	]);

	const DRAFT_DELAY_MS = 500;

	let text = $state('');
	// T-1004: what a v1 peer will see differently.
	const quoteReply = $derived(!supports(peer, 'reply'));
	const plainMarkdown = $derived(markdown && !supports(peer, 'md') && looksLikeMarkdown(text));
	let field = $state<HTMLTextAreaElement>();
	let emojiOpen = $state(false);
	let sending = $state(false);
	let draftTimer: ReturnType<typeof setTimeout> | undefined;
	let typing = false;

	const name = $derived(peer.display_name || peer.nickname);
	const length = $derived(lengthState(text));
	const canSend = $derived(text.trim().length > 0 && !length.over && !sending);

	onMount(() => {
		let alive = true;
		void chats
			.draft(peer.id)
			.then((d) => {
				if (alive && d && !text) text = d.body;
			})
			.catch(() => {});
		return () => {
			alive = false;
			flushDraft();
			if (typing) void chats.setTyping(peer.id, false).catch(() => {});
		};
	});

	function flushDraft(): void {
		if (draftTimer === undefined) return;
		clearTimeout(draftTimer);
		draftTimer = undefined;
		void chats.saveDraft(peer.id, text, null).catch(() => {});
	}

	function oninput(): void {
		clearTimeout(draftTimer);
		// An edit in progress is not a draft (the draft is stashed meanwhile).
		draftTimer = editing ? undefined : setTimeout(flushDraft, DRAFT_DELAY_MS);
		const active = text.trim().length > 0;
		if (active !== typing || active) {
			typing = active;
			void chats.setTyping(peer.id, active).catch(() => {});
		}
	}

	/** Text typed before editing started, restored when it ends. */
	let stash = '';
	let editingId: string | null = null;

	// Entering edit mode fills the field with the message.
	$effect(() => {
		const m = editing;
		untrack(() => {
			if (m && m.id !== editingId) {
				if (editingId === null) stash = text;
				editingId = m.id;
				replyTo = null;
				text = m.body;
				field?.focus();
			} else if (!m && editingId !== null) {
				editingId = null;
				text = stash;
				stash = '';
			}
		});
	});

	async function saveEdit(m: Message): Promise<void> {
		sending = true;
		try {
			await chats.edit(m.id, text.trim());
			editing = null;
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		} finally {
			sending = false;
		}
	}

	/** ↑ in an empty field edits your latest message (if it can be edited). */
	function editLast(): boolean {
		const m = chats.lastEditable(peer.id);
		const state = m ? changeState(m, peer, 'edit') : null;
		if (!m || !state?.ok) return false;
		editing = m;
		return true;
	}

	async function send(): Promise<void> {
		if (!canSend) return;
		if (editing) return saveEdit(editing);
		// The core turns the reference into a quote line for v1 peers.
		const body = text.trim();
		sending = true;
		try {
			await chats.send(peer.id, body, replyTo?.id ?? null);
			text = '';
			replyTo = null;
			clearTimeout(draftTimer);
			draftTimer = undefined;
			void chats.saveDraft(peer.id, '', null).catch(() => {});
			typing = false;
			void chats.setTyping(peer.id, false).catch(() => {});
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		} finally {
			sending = false;
			field?.focus();
		}
	}

	function onkeydown(e: KeyboardEvent): void {
		const action = composerKey(e, sendKey, platform);
		if (action === 'send') {
			e.preventDefault();
			void send();
		} else if (action === 'newline' && (e.ctrlKey || e.metaKey)) {
			// Ctrl+Enter in "Enter sends" mode is handled above; plain newline
			// is the textarea default.
			e.preventDefault();
			if (field) insertText(field, '\n');
		} else if (e.key === 'Escape' && editing) {
			e.preventDefault();
			editing = null;
		} else if (e.key === 'Escape' && replyTo) {
			e.preventDefault();
			replyTo = null;
		} else if (
			e.key === 'ArrowUp' &&
			!text &&
			!editing &&
			!e.shiftKey &&
			!e.altKey &&
			!e.ctrlKey &&
			!e.metaKey &&
			editLast()
		) {
			e.preventDefault();
		}
	}

	function onpaste(e: ClipboardEvent): void {
		const files = [...(e.clipboardData?.files ?? [])];
		if (!files.length || !onpastefiles) return;
		e.preventDefault();
		onpastefiles(files);
	}

	function addEmoji(emoji: string): void {
		emojiOpen = false;
		if (!field) return;
		field.focus();
		insertText(field, emoji);
	}

	async function attach(): Promise<void> {
		if (!pickFiles) return;
		try {
			const paths = await pickFiles();
			if (onfiles) {
				if (paths.length) onfiles(paths);
			} else for (const path of paths) await transfers.send(peer.id, path);
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		}
	}
</script>

{#if peer.trust === 'blocked'}
	<div class="locked">
		<p>{t('composer.blocked', { name })}</p>
		{#if onunblock}<Button onclick={onunblock}>{t('peers.unblock')}</Button>{/if}
	</div>
{:else if peer.outdated}
	<div class="locked">
		<p>{t('composer.outdated', { name })}</p>
	</div>
{:else if peer.trust !== 'trusted'}
	<div class="locked">
		<p>{t('composer.untrusted', { name })}</p>
		{#if ontrust}<Button variant="primary" icon="trusted" onclick={ontrust}>
				{t('peers.trust')}
			</Button>{/if}
	</div>
{:else}
	<div class="composer">
		{#if !peer.connected}
			<p class="hint">{t('composer.offline', { name })}</p>
		{/if}
		{#if plainMarkdown && !editing}
			<p class="hint">{t('composer.md_plain', { name })}</p>
		{/if}
		{#if editing}
			<div class="reply">
				<span class="reply-text">
					<strong>{t('composer.editing')}</strong>
					{editing.body}
				</span>
				<IconButton
					icon="close"
					size="sm"
					label={t('composer.cancel_edit')}
					onclick={() => (editing = null)}
				/>
			</div>
		{:else if replyTo}
			<div class="reply">
				<span class="reply-text">
					<strong>
						{t('composer.replying_to', {
							name: replyTo.direction === 'incoming' ? name : t('chat.you')
						})}
					</strong>
					{replyTo.body}
				</span>
				{#if quoteReply}<span class="degrade">{t('composer.reply_as_quote')}</span>{/if}
				<IconButton
					icon="close"
					size="sm"
					label={t('composer.cancel_reply')}
					onclick={() => (replyTo = null)}
				/>
			</div>
		{/if}
		<div class="row">
			{#if pickFiles && cameraReady}
				<Menu items={attachItems} label={t('composer.attach')} align="start">
					{#snippet trigger(props)}
						<IconButton {...props} icon="attach" label={t('composer.attach')} />
					{/snippet}
				</Menu>
				<CameraDialog
					bind:open={cameraOpen}
					devices={cameraDevices}
					onphoto={(file: File) => onpastefiles?.([file])}
				/>
			{:else if pickFiles}
				<IconButton
					icon="attach"
					label={t('composer.attach')}
					onclick={() => void attach()}
				/>
			{/if}
			<div class="field">
				<Textarea
					label={t('composer.label', { name })}
					hideLabel
					placeholder={t('composer.placeholder')}
					bind:value={text}
					bind:element={field}
					maxRows={8}
					spellcheck
					{oninput}
					{onkeydown}
					{onpaste}
				/>
			</div>
			<Popover bind:open={emojiOpen} autofocus={!touch}>
				{#snippet trigger(props)}
					<IconButton {...props} icon="emoji" label={t('composer.emoji')} />
				{/snippet}
				<EmojiPicker onpick={addEmoji} />
			</Popover>
			<IconButton
				icon="send"
				label={t('composer.send')}
				disabled={!canSend}
				onclick={() => void send()}
			/>
		</div>
		{#if length.show}
			<p class="counter" class:over={length.over} aria-live="polite">
				{length.over
					? t('composer.over', { count: -length.remaining })
					: t('composer.remaining', { count: length.remaining })}
			</p>
		{/if}
	</div>
{/if}

<style>
	.composer,
	.locked {
		border-block-start: 1px solid var(--border);
		background: var(--surface-1);
	}
	.composer {
		display: grid;
		gap: var(--space-1);
		padding: var(--space-2) var(--space-3);
	}
	.locked {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: var(--space-3);
		padding: var(--space-3);
		color: var(--text-muted);
		text-align: center;
	}
	.locked p,
	.hint,
	.counter {
		margin: 0;
	}
	.hint,
	.counter {
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
	.counter {
		text-align: end;
	}
	.counter.over {
		color: var(--danger);
	}
	.row {
		display: flex;
		align-items: flex-end;
		gap: var(--space-1);
	}
	.field {
		flex: 1;
		min-inline-size: 0;
	}
	.reply {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-1) var(--space-2);
		border-inline-start: 3px solid var(--accent);
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		font-size: var(--text-sm);
	}
	.reply-text {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text-muted);
	}
	.degrade {
		flex: none;
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
	.reply-text strong {
		color: var(--text);
	}
</style>
