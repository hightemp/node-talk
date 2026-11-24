<script lang="ts">
	// Whole-window drop overlay (T-806). Inside Tauri the webview reports
	// native drops with real paths; in a browser, HTML drag events with data.
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { isTauri } from '#lib/stores/app.ts';
	import { dropTarget, hasFiles, type Dropped } from './drop.ts';

	interface Props {
		/** The open chat's peer, if any. */
		peer: PeerView | undefined;
		ondrop: (dropped: Dropped) => void;
	}

	let { peer, ondrop }: Props = $props();

	let active = $state(false);
	let depth = 0;
	const target = $derived(dropTarget(peer));

	function finish(dropped: Dropped): void {
		active = false;
		depth = 0;
		if (target.kind === 'ok') ondrop(dropped);
	}

	onMount(() => {
		if (isTauri()) {
			let off: (() => void) | undefined;
			let stopped = false;
			void import('@tauri-apps/api/webview').then(async ({ getCurrentWebview }) => {
				const un = await getCurrentWebview().onDragDropEvent(({ payload }) => {
					if (payload.type === 'enter') active = payload.paths.length > 0;
					else if (payload.type === 'leave') active = false;
					else if (payload.type === 'drop' && active) finish({ paths: payload.paths });
				});
				if (stopped) un();
				else off = un;
			});
			return () => {
				stopped = true;
				off?.();
			};
		}

		const onEnter = (e: DragEvent) => {
			if (!hasFiles(e.dataTransfer)) return;
			e.preventDefault();
			depth++;
			active = true;
		};
		const onOver = (e: DragEvent) => {
			if (!active) return;
			e.preventDefault();
			if (e.dataTransfer) e.dataTransfer.dropEffect = target.kind === 'ok' ? 'copy' : 'none';
		};
		const onLeave = () => {
			if (!active) return;
			depth = Math.max(0, depth - 1);
			if (!depth) active = false;
		};
		const onDrop = (e: DragEvent) => {
			if (!active) return;
			e.preventDefault();
			finish({ files: [...(e.dataTransfer?.files ?? [])] });
		};
		window.addEventListener('dragenter', onEnter);
		window.addEventListener('dragover', onOver);
		window.addEventListener('dragleave', onLeave);
		window.addEventListener('drop', onDrop);
		return () => {
			window.removeEventListener('dragenter', onEnter);
			window.removeEventListener('dragover', onOver);
			window.removeEventListener('dragleave', onLeave);
			window.removeEventListener('drop', onDrop);
		};
	});
</script>

{#if active}
	<div class="drop" class:blocked={target.kind !== 'ok'} aria-live="polite">
		<div class="panel">
			<Icon name={target.kind === 'ok' ? 'upload' : 'info'} size="lg" />
			<p>
				{#if target.kind === 'ok'}
					{t('drop.send_to', { name: target.name })}
				{:else if target.kind === 'locked'}
					{t('drop.locked', { name: target.name })}
				{:else}
					{t('drop.no_chat')}
				{/if}
			</p>
		</div>
	</div>
{/if}

<style>
	.drop {
		position: fixed;
		inset: 0;
		z-index: var(--z-dialog);
		display: grid;
		place-items: center;
		padding: var(--space-6);
		background: var(--overlay);
		pointer-events: none;
	}
	.panel {
		display: grid;
		justify-items: center;
		gap: var(--space-3);
		inline-size: min(100%, 520px);
		padding: var(--space-8) var(--space-6);
		border: 2px dashed var(--accent);
		border-radius: var(--radius-xl);
		background: var(--surface-1);
		color: var(--accent);
		text-align: center;
	}
	.blocked .panel {
		border-color: var(--border);
		color: var(--text-muted);
	}
	p {
		margin: 0;
		color: var(--text);
		font-size: var(--text-lg);
		font-weight: var(--weight-bold);
	}
</style>
