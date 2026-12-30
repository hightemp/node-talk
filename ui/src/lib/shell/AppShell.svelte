<script lang="ts">
	import IdentityConflict from '#lib/features/health/IdentityConflict.svelte';
	import { onMount } from 'svelte';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { call, commands, events } from '#lib/ipc/index.ts';
	import { t } from '#lib/i18n/index.ts';
	import { app, isTauri } from '#lib/stores/app.ts';
	import {
		Banner,
		Button,
		EmptyState,
		IconButton,
		detectPlatform,
		toasts,
		type Platform
	} from '#lib/ui/index.ts';
	import Titlebar from './Titlebar.svelte';
	import Rail from './Rail.svelte';
	import Splitter from './Splitter.svelte';
	import ResizeHandles from './ResizeHandles.svelte';
	import { nav } from './nav.svelte.ts';
	import { installBack } from './back.ts';
	import { shortcuts } from './shortcuts.ts';
	import { applyZoom } from './index.ts';
	import { currentTheme } from '#lib/theme/index.ts';
	import Palette from '#lib/features/palette/Palette.svelte';
	import ShortcutsHelp from '#lib/features/palette/ShortcutsHelp.svelte';
	import { bindShortcuts, buildCommands } from '#lib/features/palette/commands.ts';
	import PeerList from '#lib/features/peers/PeerList.svelte';
	import AddPeerDialog from '#lib/features/peers/AddPeerDialog.svelte';
	import TrustPrompts from '#lib/features/peers/TrustPrompts.svelte';
	import GlobalSearch from '#lib/features/search/GlobalSearch.svelte';
	import SettingsScreen from '#lib/features/settings/SettingsScreen.svelte';
	import { appSettingsApi } from '#lib/features/settings/api.ts';
	import { appSharesApi } from '#lib/features/sharing/api.ts';
	import { appFilesApi } from '#lib/features/files/api.ts';
	import { watchLocalJob, watchTransfers } from '#lib/features/files/watch.ts';
	import FilesScreen from '#lib/features/files/FilesScreen.svelte';
	import type { PaneMemory } from '#lib/features/files/pane.svelte.ts';
	import { appStorage } from '#lib/features/files/storage.ts';
	import { withNativePickers } from '#lib/features/transfers/actions.ts';
	import type { TitlebarInfo } from '#lib/ipc/bindings.ts';
	import ChatView from '#lib/features/chat/ChatView.svelte';
	import DropZone from '#lib/features/transfers/DropZone.svelte';
	import ShareDialog from '#lib/features/share/ShareDialog.svelte';
	import UpdateDialog from '#lib/features/updates/UpdateDialog.svelte';
	import WhatsNew from '#lib/features/updates/WhatsNew.svelte';
	import { UpdatesStore } from '#lib/features/updates/store.svelte.ts';
	import {
		createMockUpdatesApi,
		makeOffer,
		tauriUpdatesApi
	} from '#lib/features/updates/updates.ts';
	import TransfersScreen from '#lib/features/transfers/TransfersScreen.svelte';
	import EventsScreen from '#lib/features/events/EventsScreen.svelte';
	import type { Dropped } from '#lib/features/transfers/drop.ts';
	import { LIST_WIDTH, clampWidth, layoutMode, stretchContent } from './layout.ts';

	const LIST_KEY = 'ui.list_width';

	let width = $state(1280);
	let titlebar = $state<{ custom: boolean; platform: Platform }>({
		custom: true,
		platform: detectPlatform()
	});
	let dnd = $state(false);
	let listWidth = $state(LIST_WIDTH.initial);
	let me = $state({ id: 'me', name: '' });

	let paletteOpen = $state(false);
	let helpOpen = $state(false);
	let addPeerOpen = $state(false);
	/** Bumped by Ctrl+F; the open chat shows or refocuses its search. */
	let chatSearch = $state(0);
	let globalSearchOpen = $state(false);

	const commandList = buildCommands({
		nav,
		chatIds: () => app.peers.sorted.map((p) => p.id),
		openPalette: () => {
			helpOpen = false;
			paletteOpen = true;
		},
		openHelp: () => {
			paletteOpen = false;
			helpOpen = true;
		},
		openAddPeer: () => {
			paletteOpen = false;
			addPeerOpen = true;
		},
		openChatSearch: () => {
			paletteOpen = false;
			chatSearch++;
		},
		openGlobalSearch: () => {
			paletteOpen = false;
			globalSearchOpen = true;
		},
		dnd: () => dnd,
		setDnd: (on) => setDnd(on),
		dark: () => currentTheme()?.dark ?? true,
		setDark: (dark) => void currentTheme()?.update({ mode: dark ? 'dark' : 'light' }),
		zoom: (action) => {
			const theme = currentTheme();
			if (theme) applyZoom(theme, action);
		}
	});
	const palettePeers = $derived(
		app.peers.sorted.map((p) => ({
			id: p.id,
			name: p.display_name || p.nickname,
			online: p.online
		}))
	);

	const mode = $derived(layoutMode(width));
	const online = $derived(app.peers.sorted.filter((p) => p.online).length);
	const showList = $derived(mode !== 'narrow' || (nav.section === 'chats' && !nav.peerId));
	const showContent = $derived(mode !== 'narrow' || nav.section !== 'chats' || !!nav.peerId);

	/** Drops go to the open chat (T-806). */
	const dropPeer = $derived(
		nav.section === 'chats' && nav.peerId ? app.peers.get(nav.peerId) : undefined
	);

	function onDrop(dropped: Dropped): void {
		const id = dropPeer?.id;
		if (!id) return;
		const staged =
			'paths' in dropped
				? app.outbox.stage(id, dropped.paths)
				: app.outbox.stagePasted(id, dropped.files);
		void staged.catch((e: unknown) =>
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' })
		);
	}

	onMount(() => {
		const offKeys = shortcuts.install(window);
		const offBack = installBack(nav);
		void updates
			.load()
			.then(() => (isTauri() ? null : updates.check()))
			.catch(() => {});
		let offUpdates: (() => void) | undefined;
		void app.backend
			.onCoreEvent((e) => updates.handle(e))
			.then((off) => (offUpdates = off))
			.catch(() => {});
		// A tapped Android notification opens its chat (T-1107), also one
		// that started the app before this listener existed.
		let offOpen: (() => void) | undefined;
		if (isTauri()) {
			void events.openChat
				.listen((e) => nav.openChat(e.payload.peer_id))
				.then((off) => (offOpen = off))
				.catch(() => {});
			void commands
				.takeOpenChat()
				.then((id) => id && nav.openChat(id))
				.catch(() => {});
		}
		const offBind = bindShortcuts(shortcuts, commandList);
		// Folder permissions and interfaces change while the app runs.
		const refreshHealth = () => void app.health.load();
		window.addEventListener('focus', refreshHealth);
		void call(commands.titlebarInfo())
			.then(
				(info) => (titlebar = { custom: info.custom, platform: info.platform as Platform })
			)
			.catch(() => {});
		void call(commands.getSetting('notifications.dnd'))
			.then((v) => (dnd = v === '1'))
			.catch(() => {});
		void call(commands.getSetting(LIST_KEY))
			.then((v) => (listWidth = clampWidth(Number(v ?? LIST_WIDTH.initial), LIST_WIDTH)))
			.catch(() => {});
		void app.backend
			.identity()
			.then((id) => (me = { id: id.peer_id, name: id.nick }))
			.catch(() => {});
		return () => {
			window.removeEventListener('focus', refreshHealth);
			offBind();
			offKeys();
			offBack();
			offUpdates?.();
			offOpen?.();
		};
	});

	// T-1210: inside Tauri the real service; the browser demo shows an offer.
	const updates = new UpdatesStore(
		isTauri()
			? tauriUpdatesApi
			: createMockUpdatesApi({
					offer:
						typeof location !== 'undefined' && location.search.includes('update')
							? makeOffer({ critical: location.search.includes('critical') })
							: null
				})
	);

	const settingsApi = appSettingsApi();
	const sharesApi = appSharesApi();
	const filesApi = appFilesApi();
	// Where the Files panes were, while the section is closed (T-1614).
	const filesMemory: PaneMemory = [];
	// Android reads shared storage by path (T-1507).
	const storage = appStorage();
	// Peers whose shares can be opened now (T-1506).
	const sharingPeers = $derived(
		app.peers.sorted.filter(
			(p) =>
				p.trust === 'trusted' &&
				p.connected &&
				p.encrypted &&
				p.shared_caps.includes('share')
		)
	);
	const watchMoves = watchTransfers((id) => app.transfers.get(id));
	// Copies between folders of this device (T-1510).
	const watchLocal = watchLocalJob((id) => app.transfers.localJob(id)?.state);
	const settingsPickers = withNativePickers({}, isTauri());
	const onTitlebar = (info: TitlebarInfo) =>
		(titlebar = { custom: info.custom, platform: info.platform as Platform });

	const openChat = (id: string) => nav.openChat(id);
	const openAt = (id: string, msgId: string) => nav.openChat(id, msgId);

	function setDnd(on: boolean) {
		dnd = on;
		void call(commands.setDnd(on)).catch(() => {});
	}

	function saveListWidth(w: number) {
		void call(commands.setSetting(LIST_KEY, String(w))).catch(() => {});
	}
</script>

<svelte:window bind:innerWidth={width} />

<div class="shell {mode}" style:--list-w="{listWidth}px">
	<Titlebar
		custom={titlebar.custom}
		platform={titlebar.platform}
		{online}
		{dnd}
		ondnd={setDnd}
		onpalette={() => (paletteOpen = true)}
		windowControls={isTauri()}
		update={updates.offer?.version ?? null}
		onupdate={() => (updates.dialogOpen = true)}
	/>
	<div class="alerts">
		<IdentityConflict health={app.health} />
		{#if mode === 'narrow'}
			<TrustPrompts peers={app.peers} onopenchat={openChat} docked />
		{/if}
		{#if updates.offer?.critical}
			<!-- FR-UP10: persistent, never forced. -->
			<Banner kind="warning" title={t('updates.banner', { version: updates.offer.version })}>
				{#snippet actions()}
					<Button size="sm" onclick={() => (updates.dialogOpen = true)}>
						{t('updates.show', { version: updates.offer?.version ?? '' })}
					</Button>
				{/snippet}
			</Banner>
		{/if}
	</div>
	<div class="body">
		{#if mode !== 'narrow'}
			<Rail {nav} unread={app.peers.totalUnread} {me} />
		{/if}
		{#if nav.section === 'chats' && showList}
			<!-- On a phone the list is the whole screen: the main landmark. -->
			<svelte:element
				this={mode === 'narrow' ? 'main' : 'aside'}
				class="list"
				aria-label={t('nav.chats')}
			>
				<div class="list-body">
					<PeerList
						peers={app.peers}
						selected={nav.peerId}
						onopen={(id: string) => nav.openChat(id)}
						onadd={() => (addPeerOpen = true)}
						health={app.health}
						onnetwork={() => nav.openSettings('network')}
					/>
				</div>
				<!-- Inside the landmark it resizes (axe "region"). -->
				{#if mode !== 'narrow'}
					<Splitter bind:width={listWidth} rule={LIST_WIDTH} oncommit={saveListWidth} />
				{/if}
			</svelte:element>
		{/if}
		{#if showContent}
			<main
				class="content"
				class:stretch={stretchContent(
					nav.section,
					!!nav.peerId && !!app.peers.get(nav.peerId)
				)}
			>
				{#if mode === 'narrow' && nav.section === 'settings'}
					<div class="back">
						<IconButton icon="back" label={t('nav.back')} onclick={() => nav.back()} />
					</div>
				{/if}
				{#if nav.section === 'chats'}
					{#if nav.peerId && app.peers.get(nav.peerId)}
						{@const peer = app.peers.get(nav.peerId)!}
						{#key peer.id}
							<ChatView
								{peer}
								stores={app}
								myName={me.name}
								onback={mode === 'narrow' ? () => nav.back() : undefined}
								searchRequest={chatSearch}
								bind:panel={nav.panelOpen}
								layout={mode}
								focus={nav.focus?.peerId === peer.id ? nav.focus : null}
							/>
						{/key}
					{:else}
						<EmptyState
							icon="chats"
							title={t('shell.select_chat')}
							description={t('shell.select_chat_hint')}
						/>
					{/if}
				{:else if nav.section === 'files'}
					<FilesScreen
						api={filesApi}
						peers={sharingPeers}
						watch={watchMoves}
						{watchLocal}
						{storage}
						trash={detectPlatform() !== 'android'}
						sharesVersion={(id: string) => app.peers.sharesVersion(id)}
						memory={filesMemory}
					/>
				{:else if nav.section === 'transfers'}
					<TransfersScreen
						stores={app}
						onopenchat={(id: string) => nav.openChat(id)}
						onsettings={(section: string) => nav.openSettings(section)}
					/>
				{:else if nav.section === 'events'}
					<EventsScreen stores={app} />
				{:else}
					<SettingsScreen
						api={settingsApi}
						stores={app}
						theme={currentTheme()}
						pickFolder={settingsPickers.pickFolder}
						pickDatabase={settingsPickers.pickDatabase}
						{dnd}
						ondnd={setDnd}
						ontitlebar={onTitlebar}
						section={nav.settingsSection}
						{updates}
						pickUpdatePackage={settingsPickers.pickUpdatePackage}
						{sharesApi}
						{storage}
					/>
				{/if}
			</main>
		{/if}
	</div>
	{#if mode === 'narrow' && !(nav.section === 'chats' && nav.peerId)}
		<!-- An open chat takes the screen; Back returns to the list (T-1106). -->
		<Rail {nav} unread={app.peers.totalUnread} {me} bottom />
	{/if}
	<Palette
		bind:open={paletteOpen}
		commands={commandList}
		peers={palettePeers}
		onopenchat={(id: string) => nav.openChat(id)}
		platform={titlebar.platform}
	/>
	<AddPeerDialog
		bind:open={addPeerOpen}
		peers={app.peers}
		onconnected={(peer: PeerView) => nav.openChat(peer.id)}
	/>
	<ShortcutsHelp bind:open={helpOpen} commands={commandList} platform={titlebar.platform} />
	{#if mode !== 'narrow'}
		<TrustPrompts peers={app.peers} onopenchat={openChat} />
	{/if}
	<GlobalSearch
		bind:open={globalSearchOpen}
		chats={app.chats}
		peers={app.peers}
		onopen={openAt}
	/>
	<DropZone peer={dropPeer} ondrop={onDrop} />
	<ShareDialog share={app.share} peers={app.peers.sorted} onsent={openChat} />
	<UpdateDialog {updates} />
	<WhatsNew {updates} />
	{#if isTauri() && titlebar.custom && titlebar.platform === 'linux'}
		<ResizeHandles />
	{/if}
</div>

<style>
	.shell {
		display: grid;
		grid-template-rows: auto auto 1fr auto;
		/* Never wider than the screen: a long titlebar shrinks instead (T-1106). */
		grid-template-columns: minmax(0, 1fr);
		block-size: 100vh;
		background: var(--bg);
	}
	.body {
		display: flex;
		min-block-size: 0;
	}
	.list {
		flex: 0 0 var(--list-w);
		display: flex;
		min-inline-size: 0;
		border-inline-end: 1px solid var(--border);
		background: var(--surface-1);
	}
	.list-body {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-inline-size: 0;
		overflow: hidden;
	}
	.narrow .list {
		flex: 1;
	}
	.content {
		position: relative;
		display: grid;
		flex: 1;
		grid-template-columns: minmax(0, 1fr);
		place-items: center;
		min-inline-size: 0;
	}
	.content.stretch {
		place-items: stretch;
		min-block-size: 0;
	}
	.back {
		position: absolute;
		inset-block-start: var(--space-2);
		inset-inline-start: var(--space-2);
	}
</style>
