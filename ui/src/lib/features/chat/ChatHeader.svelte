<script lang="ts">
	// Chat header (T-803): who, presence or typing, encryption marker and
	// the peer menu.
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { Avatar, IconButton, Menu, Tooltip, type MenuEntry } from '#lib/ui/index.ts';
	import { isEncrypted, relativeTime } from '#lib/features/peers/peers.ts';

	interface Props {
		peer: PeerView;
		typing: boolean;
		menu: MenuEntry[];
		now?: number;
		/** Narrow layouts: back to the peer list. */
		onback?: () => void;
		/** Opens the in-chat search (T-811). */
		onsearch?: () => void;
		/** Peer card tabs (T-815). */
		oninfo?: () => void;
		onfiles?: () => void;
		/** Which peer card tab is showing, for the pressed state. */
		panel?: 'info' | 'files' | null;
	}

	let {
		peer,
		typing,
		menu,
		now = Math.floor(Date.now() / 1000),
		onback,
		onsearch,
		oninfo,
		onfiles,
		panel = null
	}: Props = $props();

	/** Below this width the view buttons move into the menu (T-1106). */
	const COMPACT_BELOW = 480;
	let width = $state(Infinity);
	const compact = $derived(width < COMPACT_BELOW);
	const items = $derived<MenuEntry[]>(
		compact
			? [
					...(onsearch
						? [
								{
									id: 'search',
									label: t('chat.search'),
									icon: 'search' as const,
									onSelect: onsearch
								}
							]
						: []),
					...(onfiles
						? [
								{
									id: 'files',
									label: t('chat.peer_files'),
									icon: 'folder' as const,
									onSelect: onfiles
								}
							]
						: []),
					...(oninfo
						? [
								{
									id: 'info',
									label: t('chat.peer_info'),
									icon: 'info' as const,
									onSelect: oninfo
								}
							]
						: []),
					{ separator: true as const },
					...menu
				]
			: menu
	);
	const name = $derived(peer.display_name || peer.nickname);
	const encrypted = $derived(isEncrypted(peer));
	const status = $derived(
		typing
			? t('chat.typing')
			: peer.online
				? t('peers.online')
				: peer.last_seen
					? t('peers.last_seen', { when: relativeTime(peer.last_seen, now, i18n.locale) })
					: ''
	);
</script>

<header class="chat-header" class:compact bind:clientWidth={width}>
	{#if onback}<IconButton icon="back" label={t('nav.back')} onclick={onback} />{/if}
	<Avatar id={peer.id} {name} online={peer.online} />
	<div class="who">
		<h2>{name}</h2>
		<p class:typing aria-live="polite">{status}</p>
	</div>
	<Tooltip text={t(encrypted ? 'chat.encrypted_hint' : 'chat.unencrypted_hint')}>
		{#snippet children(props)}
			<button {...props} type="button" class="lock" class:open={!encrypted}>
				{#if encrypted}
					<Icon name="encrypted" size="sm" label={t('chat.encrypted')} />
				{:else}
					<!-- T-1004: plain v1 sessions are marked in words, not just an icon. -->
					<Icon name="unencrypted" size="sm" />
					<span class="open-label">{t('chat.unencrypted')}</span>
				{/if}
			</button>
		{/snippet}
	</Tooltip>
	{#if onsearch && !compact}
		<IconButton icon="search" label={t('chat.search')} onclick={onsearch} />
	{/if}
	{#if onfiles && !compact}
		<IconButton
			icon="folder"
			label={t('chat.peer_files')}
			pressed={panel === 'files'}
			onclick={onfiles}
		/>
	{/if}
	{#if oninfo && !compact}
		<IconButton
			icon="info"
			label={t('chat.peer_info')}
			pressed={panel === 'info'}
			onclick={oninfo}
		/>
	{/if}
	<Menu {items} label={t('peers.more', { name })}>
		{#snippet trigger(props)}
			<IconButton {...props} icon="more" label={t('peers.more', { name })} />
		{/snippet}
	</Menu>
</header>

<style>
	.chat-header {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-block-size: 56px;
		padding: var(--space-2) var(--space-4);
		border-block-end: 1px solid var(--border);
		background: var(--surface-1);
	}
	.chat-header.compact {
		gap: var(--space-2);
		padding-inline: var(--space-2);
	}
	.who {
		flex: 1;
		min-inline-size: 0;
	}
	h2,
	p {
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	h2 {
		font-size: var(--text-md);
		font-weight: var(--weight-bold);
	}
	p {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	p.typing {
		color: var(--accent);
	}
	.lock {
		display: inline-flex;
		border: none;
		background: transparent;
		cursor: help;
		padding: var(--space-1);
		border-radius: var(--radius-sm);
		color: var(--accent);
	}
	.lock.open {
		align-items: center;
		gap: var(--space-1);
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-xs);
		white-space: nowrap;
	}
</style>
