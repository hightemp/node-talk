<script lang="ts">
	// One chat: header, timeline and composer (T-802..T-804).
	import { onMount, untrack } from 'svelte';
	import { open as openDialog } from '@tauri-apps/plugin-dialog';
	import { call, commands } from '#lib/ipc/index.ts';
	import type { Message, PeerView } from '#lib/ipc/backend.ts';
	import type { Stores } from '#lib/stores/index.svelte.ts';
	import { isTauri } from '#lib/stores/app.ts';
	import PeerDialogs from '#lib/features/peers/PeerDialogs.svelte';
	import { PeerDialogState, createPeerActions } from '#lib/features/peers/actions.svelte.ts';
	import { peerMenu } from '#lib/features/peers/peers.ts';
	import ChatHeader from './ChatHeader.svelte';
	import Timeline from './Timeline.svelte';
	import Composer from './Composer.svelte';
	import type { MessageStyle } from './timeline.ts';
	import { SEND_KEY_SETTING, type SendKey } from './composer.ts';
	import {
		createFileActions,
		withNativePickers,
		type FilePickers
	} from '#lib/features/transfers/actions.ts';
	import SendFilesDialog from '#lib/features/transfers/SendFilesDialog.svelte';
	import { toasts } from '#lib/ui/index.ts';
	import ChatSearch from '#lib/features/search/ChatSearch.svelte';

	interface Props {
		peer: PeerView;
		stores: Stores;
		myName?: string;
		/** Native file picker; defaults to the dialog plugin inside Tauri. */
		pickFiles?: () => Promise<string[]>;
		/** Native folder and save pickers for file cards (T-805). */
		pickFolder?: FilePickers['pickFolder'];
		pickSavePath?: FilePickers['pickSavePath'];
		onback?: () => void;
		/** Changes to open (or refocus) the in-chat search (T-811). */
		searchRequest?: number;
		/** A message to scroll to (global search hit). */
		focus?: { msgId: string } | null;
	}

	let {
		peer,
		stores,
		myName = '',
		pickFiles,
		pickFolder,
		pickSavePath,
		onback,
		searchRequest = 0,
		focus = null
	}: Props = $props();

	const STYLE_SETTING = 'chat.message_style';

	let replyTo = $state<Message | null>(null);
	let sendKey = $state<SendKey>('enter');
	let messageStyle = $state<MessageStyle>('bubbles');
	const dialogs = new PeerDialogState();
	let searchOpen = $state(false);
	let hit = $state<{ id: string } | null>(null);
	let terms = $state<string[]>([]);
	let searchBar = $state<{ focus(): void }>();
	// The store set never changes for a mounted view.
	const actions = createPeerActions(
		untrack(() => stores.peers),
		dialogs
	);

	const tauriPicker = async (): Promise<string[]> => {
		const picked = await openDialog({ multiple: true, directory: false });
		return picked === null ? [] : Array.isArray(picked) ? picked : [picked];
	};
	const picker = $derived(pickFiles ?? (isTauri() ? tauriPicker : undefined));

	// Pickers are fixed for a mounted view, like the store set.
	const onfile = untrack(() =>
		createFileActions(
			stores.transfers,
			withNativePickers({ pickFolder, pickSavePath }, isTauri())
		)
	);

	const stage = (p: Promise<number>) =>
		p.catch((e: unknown) =>
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' })
		);

	/** Loads history up to the message, then lets the timeline scroll. */
	async function jumpTo(msgId: string): Promise<void> {
		const found = await stores.chats.reveal(peer.id, msgId).catch(() => false);
		if (found) hit = { id: msgId };
	}

	function onresult(m: { id: string } | null, t: string[]): void {
		terms = t;
		if (m) void jumpTo(m.id);
		else hit = null;
	}

	function closeSearch(): void {
		searchOpen = false;
		terms = [];
		hit = null;
	}

	// A global search hit for this chat.
	$effect(() => {
		const f = focus;
		if (f) untrack(() => void jumpTo(f.msgId));
	});

	// Ctrl+F: open the bar, or select its text when it is already open.
	// The value at mount is an old request (from another chat).
	const firstRequest = untrack(() => searchRequest);
	$effect(() => {
		if (searchRequest === firstRequest) return;
		untrack(() => {
			if (searchOpen) searchBar?.focus();
			else searchOpen = true;
		});
	});

	onMount(() => {
		void call(commands.getSetting(SEND_KEY_SETTING))
			.then((v) => {
				if (v === 'mod_enter' || v === 'enter') sendKey = v;
			})
			.catch(() => {});
		void call(commands.getSetting(STYLE_SETTING))
			.then((v) => {
				if (v === 'list' || v === 'bubbles') messageStyle = v;
			})
			.catch(() => {});
	});
</script>

<section class="chat" aria-label={peer.display_name || peer.nickname}>
	<ChatHeader
		{peer}
		typing={stores.chats.isTyping(peer.id)}
		menu={peerMenu(peer, actions)}
		{onback}
		onsearch={() => (searchOpen = true)}
	/>
	{#if searchOpen}
		<ChatSearch
			bind:this={searchBar}
			chats={stores.chats}
			peerId={peer.id}
			{onresult}
			onclose={closeSearch}
		/>
	{/if}
	<Timeline
		{peer}
		chats={stores.chats}
		{messageStyle}
		{myName}
		onreply={(m: Message) => (replyTo = m)}
		transfers={stores.transfers}
		{onfile}
		focus={hit}
		highlight={terms}
	/>
	<Composer
		{peer}
		chats={stores.chats}
		transfers={stores.transfers}
		bind:replyTo
		{sendKey}
		pickFiles={picker}
		onfiles={(paths: string[]) => void stage(stores.outbox.stage(peer.id, paths))}
		onpastefiles={(files: File[]) => void stage(stores.outbox.stagePasted(peer.id, files))}
		ontrust={() => actions.setTrust(peer, 'trusted')}
		onunblock={() => actions.setTrust(peer, 'unknown')}
	/>
</section>

<PeerDialogs peers={stores.peers} {dialogs} />
<SendFilesDialog
	outbox={stores.outbox}
	peerId={peer.id}
	name={peer.display_name || peer.nickname}
/>

<style>
	.chat {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
</style>
