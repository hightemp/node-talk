<script lang="ts">
	import { onMount } from 'svelte';
	import { call, commands } from '#lib/ipc/index.ts';
	import { t } from '#lib/i18n/index.ts';
	import { app, isTauri } from '#lib/stores/app.ts';
	import {
		Avatar,
		Badge,
		EmptyState,
		IconButton,
		detectPlatform,
		type Platform
	} from '#lib/ui/index.ts';
	import Titlebar from './Titlebar.svelte';
	import Rail from './Rail.svelte';
	import Splitter from './Splitter.svelte';
	import ResizeHandles from './ResizeHandles.svelte';
	import { nav } from './nav.svelte.ts';
	import { shortcuts } from './shortcuts.ts';
	import { applyZoom } from './index.ts';
	import { currentTheme } from '#lib/theme/index.ts';
	import Palette from '#lib/features/palette/Palette.svelte';
	import ShortcutsHelp from '#lib/features/palette/ShortcutsHelp.svelte';
	import { bindShortcuts, buildCommands } from '#lib/features/palette/commands.ts';
	import { LIST_WIDTH, clampWidth, layoutMode } from './layout.ts';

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

	onMount(() => {
		const offKeys = shortcuts.install(window);
		const offBind = bindShortcuts(shortcuts, commandList);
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
			offBind();
			offKeys();
		};
	});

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
	/>
	<div class="body">
		{#if mode !== 'narrow'}
			<Rail {nav} unread={app.peers.totalUnread} {me} />
		{/if}
		{#if nav.section === 'chats' && showList}
			<aside class="list" aria-label={t('nav.chats')}>
				<ul>
					{#each app.peers.sorted as peer (peer.id)}
						<li>
							<button
								class="peer"
								aria-current={nav.peerId === peer.id ? 'true' : undefined}
								onclick={() => nav.openChat(peer.id)}
							>
								<Avatar
									id={peer.id}
									name={peer.display_name || peer.nickname}
									online={peer.online}
								/>
								<span class="name">{peer.display_name || peer.nickname}</span>
								{#if app.peers.unread(peer.id) > 0}<Badge>
										{app.peers.unread(peer.id)}
									</Badge>{/if}
							</button>
						</li>
					{/each}
				</ul>
			</aside>
			{#if mode !== 'narrow'}
				<Splitter bind:width={listWidth} rule={LIST_WIDTH} oncommit={saveListWidth} />
			{/if}
		{/if}
		{#if showContent}
			<main class="content">
				{#if mode === 'narrow' && (nav.peerId || nav.section !== 'chats')}
					<div class="back">
						<IconButton icon="back" label={t('nav.back')} onclick={() => nav.back()} />
					</div>
				{/if}
				{#if nav.section === 'chats'}
					{#if nav.peerId}
						<EmptyState
							icon="chats"
							title={app.peers.get(nav.peerId)?.nickname ?? ''}
							description={t('shell.coming_soon')}
						/>
					{:else}
						<EmptyState
							icon="chats"
							title={t('shell.select_chat')}
							description={t('shell.select_chat_hint')}
						/>
					{/if}
				{:else}
					<EmptyState
						icon={nav.section === 'transfers'
							? 'transfers'
							: nav.section === 'events'
								? 'events'
								: 'settings'}
						title={t(`nav.${nav.section}`)}
						description={t('shell.coming_soon')}
					/>
				{/if}
			</main>
		{/if}
	</div>
	{#if mode === 'narrow'}
		<Rail {nav} unread={app.peers.totalUnread} {me} bottom />
	{/if}
	<Palette
		bind:open={paletteOpen}
		commands={commandList}
		peers={palettePeers}
		onopenchat={(id: string) => nav.openChat(id)}
		platform={titlebar.platform}
	/>
	<ShortcutsHelp bind:open={helpOpen} commands={commandList} platform={titlebar.platform} />
	{#if isTauri() && titlebar.custom && titlebar.platform === 'linux'}
		<ResizeHandles />
	{/if}
</div>

<style>
	.shell {
		display: grid;
		grid-template-rows: auto 1fr auto;
		block-size: 100vh;
		background: var(--bg);
	}
	.body {
		display: flex;
		min-block-size: 0;
	}
	.list {
		flex: 0 0 var(--list-w);
		overflow-y: auto;
		border-inline-end: 1px solid var(--border);
		background: var(--surface-1);
	}
	.narrow .list {
		flex: 1;
	}
	ul {
		margin: 0;
		padding: var(--space-2);
		list-style: none;
	}
	.peer {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		inline-size: 100%;
		padding: var(--space-2);
		border: none;
		border-radius: var(--radius-md);
		background: transparent;
		color: var(--text);
		font: inherit;
		text-align: start;
		cursor: pointer;
	}
	.peer:hover {
		background: var(--surface-2);
	}
	.peer[aria-current='true'] {
		background: var(--accent-soft);
	}
	.name {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.content {
		position: relative;
		display: grid;
		flex: 1;
		place-items: center;
		min-inline-size: 0;
	}
	.back {
		position: absolute;
		inset-block-start: var(--space-2);
		inset-inline-start: var(--space-2);
	}
</style>
