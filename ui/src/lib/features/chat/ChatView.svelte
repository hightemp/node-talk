<script lang="ts">
	// One chat: header, timeline and composer (T-802..T-804).
	import { onMount, untrack } from 'svelte';
	import type { MediaDevicesLike } from '#lib/features/camera/camera.ts';
	import { open as openDialog } from '@tauri-apps/plugin-dialog';
	import { call, commands } from '#lib/ipc/index.ts';
	import { t } from '#lib/i18n/index.ts';
	import type { Message, PeerView, Transfer } from '#lib/ipc/backend.ts';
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
	import ImageViewer from '#lib/features/transfers/ImageViewer.svelte';
	import { pictures } from '#lib/features/transfers/viewer.ts';
	import { Banner, Button, toasts } from '#lib/ui/index.ts';
	import ChatSearch from '#lib/features/search/ChatSearch.svelte';
	import PeerPanel from '#lib/features/peers/PeerPanel.svelte';
	import type { PanelTab } from '#lib/features/peers/panel.ts';
	import Splitter from '#lib/shell/Splitter.svelte';
	import { PANEL_WIDTH, clampWidth } from '#lib/shell/layout.ts';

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
		/** Peer card open (T-815); shared with the shell's back navigation. */
		panel?: boolean;
		/** Shell layout: the card is a column, an overlay or a full sheet. */
		layout?: 'wide' | 'medium' | 'narrow';
		/** Cameras for "Take photo" (T-1402); the browser's by default. */
		cameraDevices?: MediaDevicesLike;
	}

	let {
		peer,
		stores,
		myName = '',
		pickFiles,
		pickFolder,
		pickSavePath,
		cameraDevices,
		onback,
		searchRequest = 0,
		focus = null,
		panel = $bindable(false),
		layout = 'wide'
	}: Props = $props();

	const STYLE_SETTING = 'chat.message_style';
	const MARKDOWN_SETTING = 'chat.markdown';
	let markdown = $state(true);

	let replyTo = $state<Message | null>(null);
	let editing = $state<Message | null>(null);
	/** Image viewer (T-909): the chat's pictures and where to start. */
	let viewing = $state<{ items: Transfer[]; start: number } | null>(null);
	function view(t: Transfer): void {
		const items = pictures(stores.transfers.ofPeer(peer.id), peer.id);
		const start = items.findIndex((x) => x.id === t.id);
		viewing = { items: start < 0 ? [t] : items, start: Math.max(0, start) };
	}
	const startEdit = (m: Message) => (editing = m);
	let sendKey = $state<SendKey>('enter');
	let messageStyle = $state<MessageStyle>('bubbles');
	const dialogs = new PeerDialogState();
	let searchOpen = $state(false);
	let panelTab = $state<PanelTab>('info');
	let panelWidth = $state(PANEL_WIDTH.initial);
	const PANEL_KEY = 'ui.panel_width';

	/** Header buttons: open on a tab, or close when that tab is showing. */
	function togglePanel(which: PanelTab): void {
		if (panel && panelTab === which) panel = false;
		else {
			panelTab = which;
			panel = true;
		}
	}
	function showMessage(msgId: string): void {
		if (layout !== 'wide') panel = false;
		void jumpTo(msgId);
	}
	const savePanelWidth = (w: number) =>
		void call(commands.setSetting(PANEL_KEY, String(w))).catch(() => {});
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
			withNativePickers({ pickFolder, pickSavePath }, isTauri()),
			(id) => stores.peers.get(id)
		)
	);

	const stage = (p: Promise<number>) =>
		p.catch((e: unknown) =>
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' })
		);

	const allowDowngrade = () =>
		void stores.peers
			.setAllowDowngrade(peer.id, true)
			.catch((e: unknown) =>
				toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' })
			);

	const jumpToQuote = (id: string) => void jumpTo(id);

	/** Loads history up to the message, then lets the timeline scroll. */
	async function jumpTo(msgId: string): Promise<void> {
		const found = await stores.chats.reveal(peer.id, msgId).catch(() => false);
		if (found) hit = { id: msgId };
	}

	function onresult(m: { id: string } | null, found: string[]): void {
		terms = found;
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
		void call(commands.getSetting(PANEL_KEY))
			.then((v) => (panelWidth = clampWidth(Number(v ?? PANEL_WIDTH.initial), PANEL_WIDTH)))
			.catch(() => {});
		void call(commands.getSetting(SEND_KEY_SETTING))
			.then((v) => {
				if (v === 'mod_enter' || v === 'enter') sendKey = v;
			})
			.catch(() => {});
		void call(commands.getSetting(MARKDOWN_SETTING))
			.then((v) => (markdown = v !== '0'))
			.catch(() => {});
		void call(commands.getSetting(STYLE_SETTING))
			.then((v) => {
				if (v === 'list' || v === 'bubbles') messageStyle = v;
			})
			.catch(() => {});
	});
</script>

<div class="view {layout}" style:--panel-w="{panelWidth}px">
	<section class="chat" aria-label={peer.display_name || peer.nickname}>
		<ChatHeader
			{peer}
			typing={stores.chats.isTyping(peer.id)}
			menu={peerMenu(peer, actions)}
			{onback}
			onsearch={() => (searchOpen = true)}
			oninfo={() => togglePanel('info')}
			onfiles={() => togglePanel('files')}
			panel={panel ? panelTab : null}
		/>
		{#if peer.downgrade_rejected}
			<div class="notice">
				<Banner
					kind="warning"
					title={t('chat.downgrade_title', { name: peer.display_name || peer.nickname })}
					description={t('chat.downgrade_hint')}
				>
					{#snippet actions()}
						<Button size="sm" onclick={allowDowngrade}>
							{t('chat.downgrade_allow')}
						</Button>
					{/snippet}
				</Banner>
			</div>
		{/if}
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
			onjump={jumpToQuote}
			onedit={startEdit}
			{markdown}
			onview={view}
		/>
		<Composer
			{peer}
			chats={stores.chats}
			transfers={stores.transfers}
			bind:replyTo
			bind:editing
			{sendKey}
			pickFiles={picker}
			{cameraDevices}
			onfiles={(paths: string[]) => void stage(stores.outbox.stage(peer.id, paths))}
			onpastefiles={(files: File[]) => void stage(stores.outbox.stagePasted(peer.id, files))}
			{markdown}
			ontrust={() => actions.setTrust(peer, 'trusted')}
			onunblock={() => actions.setTrust(peer, 'unknown')}
		/>
	</section>
	{#if panel}
		{#if layout === 'wide'}
			<Splitter
				bind:width={panelWidth}
				rule={PANEL_WIDTH}
				direction={-1}
				oncommit={savePanelWidth}
			/>
		{/if}
		<div class="side">
			<PeerPanel
				{peer}
				{stores}
				{actions}
				bind:tab={panelTab}
				onclose={() => (panel = false)}
				{onfile}
				onshowmessage={showMessage}
			/>
		</div>
	{/if}
</div>

<PeerDialogs peers={stores.peers} {dialogs} />
{#if viewing}
	<ImageViewer
		items={viewing.items}
		start={viewing.start}
		transfers={stores.transfers}
		onclose={() => (viewing = null)}
		onaction={onfile}
	/>
{/if}
<SendFilesDialog
	outbox={stores.outbox}
	peerId={peer.id}
	name={peer.display_name || peer.nickname}
/>

<style>
	.view {
		position: relative;
		display: flex;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
	.side {
		flex: 0 0 var(--panel-w);
		min-block-size: 0;
	}
	.medium .side,
	.narrow .side {
		position: absolute;
		inset-block: 0;
		inset-inline-end: 0;
		z-index: var(--z-popover);
		inline-size: min(var(--panel-w), 100%);
		box-shadow: -8px 0 24px var(--shadow);
	}
	.narrow .side {
		inline-size: 100%;
		box-shadow: none;
	}
	.notice {
		padding: var(--space-2) var(--space-3) 0;
	}
	.chat {
		flex: 1;
		min-inline-size: 0;
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
</style>
