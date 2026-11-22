<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';

	const win = getCurrentWindow();
	let maximized = $state(false);

	onMount(() => {
		let off: (() => void) | undefined;
		const sync = () => void win.isMaximized().then((m) => (maximized = m));
		sync();
		void win.onResized(sync).then((u) => (off = u));
		return () => off?.();
	});
</script>

<div class="controls">
	<button aria-label={t('titlebar.minimize')} onclick={() => void win.minimize()}>
		<Icon name="window-minimize" size="sm" />
	</button>
	<button
		aria-label={maximized ? t('titlebar.restore') : t('titlebar.maximize')}
		onclick={() => void win.toggleMaximize()}
	>
		<Icon name={maximized ? 'window-restore' : 'window-maximize'} size="sm" />
	</button>
	<button class="close" aria-label={t('titlebar.close')} onclick={() => void win.close()}>
		<Icon name="window-close" size="sm" />
	</button>
</div>

<style>
	.controls {
		display: flex;
		align-self: stretch;
	}
	button {
		display: grid;
		place-items: center;
		inline-size: calc(46px * var(--scale, 1));
		border: none;
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
	}
	button:hover {
		background: var(--surface-3);
		color: var(--text);
	}
	.close:hover {
		background: var(--danger);
		color: var(--bg);
	}
</style>
