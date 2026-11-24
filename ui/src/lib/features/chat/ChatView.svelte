<script lang="ts">
	// One chat: header, timeline and composer (T-802..T-804).
	import { onMount, untrack } from 'svelte';
	import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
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
	import { createFileActions, type FilePickers } from '#lib/features/transfers/actions.ts';
	import SendFilesDialog from '#lib/features/transfers/SendFilesDialog.svelte';
	import { toasts } from '#lib/ui/index.ts';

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
	}

	let {
		peer,
		stores,
		myName = '',
		pickFiles,
		pickFolder,
		pickSavePath,
		onback
	}: Props = $props();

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

	const tauriFolder = async (): Promise<string | null> => {
		const picked = await openDialog({ directory: true, multiple: false });
		return typeof picked === 'string' ? picked : null;
	};
	const tauriSave = (suggested: string): Promise<string | null> =>
		saveDialog({ defaultPath: suggested });
	// Pickers are fixed for a mounted view, like the store set.
	const onfile = untrack(() =>
		createFileActions(stores.transfers, {
			pickFolder: pickFolder ?? (isTauri() ? tauriFolder : undefined),
			pickSavePath: pickSavePath ?? (isTauri() ? tauriSave : undefined)
		})
	);

	const stage = (p: Promise<number>) =>
		p.catch((e: unknown) =>
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' })
		);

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
		transfers={stores.transfers}
		{onfile}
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
