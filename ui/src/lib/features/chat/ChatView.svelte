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

	interface Props {
		peer: PeerView;
		stores: Stores;
		myName?: string;
		/** Native file picker; defaults to the dialog plugin inside Tauri. */
		pickFiles?: () => Promise<string[]>;
		onback?: () => void;
	}

	let { peer, stores, myName = '', pickFiles, onback }: Props = $props();

	const STYLE_SETTING = 'chat.message_style';

	let replyTo = $state<Message | null>(null);
	let sendKey = $state<SendKey>('enter');
	let messageStyle = $state<MessageStyle>('bubbles');
	const dialogs = new PeerDialogState();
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
	/>
	<Timeline
		{peer}
		chats={stores.chats}
		{messageStyle}
		{myName}
		onreply={(m: Message) => (replyTo = m)}
	/>
	<Composer
		{peer}
		chats={stores.chats}
		transfers={stores.transfers}
		bind:replyTo
		{sendKey}
		pickFiles={picker}
		ontrust={() => actions.setTrust(peer, 'trusted')}
		onunblock={() => actions.setTrust(peer, 'unknown')}
	/>
</section>

<PeerDialogs peers={stores.peers} {dialogs} />

<style>
	.chat {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
</style>
