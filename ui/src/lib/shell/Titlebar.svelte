<script lang="ts">
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import { IconButton, Kbd, type Platform } from '#lib/ui/index.ts';
	import WindowControls from './WindowControls.svelte';

	interface Props {
		/** App draws its own titlebar (false = system decorations). */
		custom: boolean;
		platform: Platform;
		online?: number;
		dnd?: boolean;
		ondnd?: (on: boolean) => void;
		onpalette?: () => void;
		/** Native window buttons (needs the Tauri window API). */
		windowControls?: boolean;
		/** Only the brand, drag area and window buttons (first-run wizard). */
		minimal?: boolean;
		/** An update is available: its version (T-1210). */
		update?: string | null;
		onupdate?: () => void;
	}

	let {
		custom,
		platform,
		online = 0,
		dnd = false,
		ondnd,
		onpalette,
		windowControls = true,
		minimal = false,
		update = null,
		onupdate
	}: Props = $props();
	const mac = $derived(platform === 'macos');
	const drag = $derived(custom ? '' : undefined);
</script>

<header
	class="titlebar"
	class:custom
	class:traffic-lights={custom && mac}
	data-tauri-drag-region={drag}
>
	{#if custom}
		<h1 class="brand" data-tauri-drag-region>{t('app.name')}</h1>
	{/if}
	{#if minimal}
		<span class="fill" data-tauri-drag-region={drag}></span>
	{:else}
		<button class="palette" onclick={onpalette}>
			<Icon name="search" size="sm" />
			<span>{t('titlebar.palette')}</span>
			<Kbd shortcut="Mod+K" {platform} />
		</button>
		<div class="status" data-tauri-drag-region={drag}>
			{#if update}
				<IconButton
					icon="download"
					label={t('updates.indicator', { version: update })}
					size="sm"
					onclick={() => onupdate?.()}
				/>
			{/if}
			<span class="network" class:none={online === 0}>
				<Icon name={online > 0 ? 'online' : 'offline'} size="sm" />
				{online > 0
					? t('network.peers_online', { count: online })
					: t('network.nobody_online')}
			</span>
			<IconButton
				icon={dnd ? 'dnd' : 'notifications'}
				label={dnd ? t('titlebar.dnd_on') : t('titlebar.dnd_off')}
				pressed={dnd}
				size="sm"
				onclick={() => ondnd?.(!dnd)}
			/>
		</div>
	{/if}
	{#if windowControls && custom && !mac && platform !== 'android'}
		<WindowControls />
	{/if}
</header>

<style>
	.titlebar {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		block-size: var(--titlebar-h);
		padding-inline: var(--space-3) 0;
		border-block-end: 1px solid var(--border);
		background: var(--surface-1);
		user-select: none;
		z-index: var(--z-titlebar);
	}
	.fill {
		flex: 1;
		align-self: stretch;
	}
	.titlebar:not(.custom) {
		padding-inline-end: var(--space-3);
	}
	.traffic-lights {
		/* Room for the native macOS traffic lights (overlay titlebar). */
		padding-inline-start: calc(78px + var(--space-2));
	}
	.brand {
		margin: 0;
		font-size: inherit;
		font-weight: var(--weight-bold);
		color: var(--text-muted);
	}
	.palette {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		flex: 0 1 420px;
		min-inline-size: 0;
		block-size: calc(var(--titlebar-h) - 12px);
		margin-inline: auto;
		padding-inline: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--surface-2);
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-sm);
		cursor: pointer;
	}
	.palette span {
		flex: 1;
		overflow: hidden;
		text-align: start;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.palette:hover {
		border-color: var(--border-strong);
	}
	.status {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding-inline-end: var(--space-2);
	}
	.network {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		color: var(--success);
		font-size: var(--text-sm);
		white-space: nowrap;
	}
	.network.none {
		color: var(--text-muted);
	}
	@media (max-width: 719px) {
		.network {
			display: none;
		}
	}
</style>
