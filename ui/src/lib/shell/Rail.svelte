<script lang="ts">
	import { t, type MessageKey } from '#lib/i18n/index.ts';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import { Avatar, Tooltip } from '#lib/ui/index.ts';
	import type { NavState, Section } from './nav.svelte.ts';

	interface Props {
		nav: NavState;
		unread: number;
		me: { id: string; name: string };
		/** Bottom bar on narrow layouts instead of the vertical rail. */
		bottom?: boolean;
	}

	let { nav, unread, me, bottom = false }: Props = $props();

	const items: { section: Section; icon: IconName; label: MessageKey }[] = [
		{ section: 'chats', icon: 'chats', label: 'nav.chats' },
		{ section: 'files', icon: 'folder', label: 'nav.files' },
		{ section: 'transfers', icon: 'transfers', label: 'nav.transfers' },
		{ section: 'events', icon: 'events', label: 'nav.events' },
		{ section: 'settings', icon: 'settings', label: 'nav.settings' }
	];
	const badge = (n: number) => (n > 99 ? '99+' : String(n));
</script>

<nav class="rail" class:bottom aria-label={t('nav.main')}>
	{#each items as item (item.section)}
		<Tooltip text={t(item.label)} side={bottom ? 'top' : 'right'} disabled={bottom}>
			{#snippet children(props)}
				<button
					{...props}
					class="item"
					aria-current={nav.section === item.section ? 'page' : undefined}
					onclick={() => nav.go(item.section)}
				>
					<!-- The name comes from the content, not aria-label, so the
					     visible caption and badge are part of it (T-1301). -->
					<Icon name={item.icon} />
					<span class={bottom ? 'caption' : 'sr-only'}>{t(item.label)}</span>
					{#if item.section === 'chats' && unread > 0}
						<span class="badge">
							<span aria-hidden="true">{badge(unread)}</span>
							<span class="sr-only">
								{t('nav.unread_count', { n: badge(unread) })}
							</span>
						</span>
					{/if}
				</button>
			{/snippet}
		</Tooltip>
	{/each}
	{#if !bottom}
		<span class="me"><Avatar id={me.id} name={me.name} size="sm" /></span>
	{/if}
</nav>

<style>
	.rail {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--space-1);
		inline-size: var(--rail-w);
		padding-block: var(--space-3);
		border-inline-end: 1px solid var(--border);
		background: var(--surface-1);
	}
	.rail.bottom {
		flex-direction: row;
		justify-content: space-around;
		inline-size: auto;
		padding-block: var(--space-1);
		border-inline-end: none;
		border-block-start: 1px solid var(--border);
	}
	.item {
		position: relative;
		display: grid;
		place-items: center;
		gap: 2px;
		inline-size: calc(44px * var(--scale, 1));
		min-block-size: calc(44px * var(--scale, 1));
		border: none;
		border-radius: var(--radius-lg);
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
	}
	.bottom .item {
		inline-size: auto;
		flex: 1;
	}
	.item:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.item[aria-current='page'] {
		background: var(--accent-soft);
		color: color-mix(in srgb, var(--accent) 75%, var(--text));
	}
	.caption {
		font-size: var(--text-xs);
	}
	.badge {
		position: absolute;
		inset-block-start: 4px;
		inset-inline-end: 4px;
		min-inline-size: 18px;
		padding-inline: 4px;
		border-radius: var(--radius-full);
		background: var(--accent);
		color: var(--accent-text);
		font-size: 10px;
		font-weight: var(--weight-bold);
		line-height: 18px;
	}
	.me {
		margin-block-start: auto;
	}
</style>
