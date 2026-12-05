<script lang="ts">
	// Full-screen image viewer (T-909): the pictures of a chat, paging with
	// ←/→, zoom with +/−/0, the wheel or the buttons, drag to pan when
	// zoomed, Escape closes. Shows the thumbnail until the full picture
	// (finished transfers only) has loaded.
	import { onMount, untrack } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { Transfer } from '#lib/ipc/backend.ts';
	import type { TransfersStore } from '#lib/stores/index.svelte.ts';
	import { IconButton } from '#lib/ui/index.ts';
	import type { FileAction } from './progress.ts';
	import { fullAvailable, paged, zoomed } from './viewer.ts';

	interface Props {
		items: Transfer[];
		/** Index of the picture shown first. */
		start: number;
		transfers: TransfersStore;
		onclose: () => void;
		onaction?: (transfer: Transfer, action: FileAction) => void;
	}

	let { items, start, transfers, onclose, onaction }: Props = $props();

	let index = $state(untrack(() => Math.max(0, Math.min(start, items.length - 1))));
	let zoom = $state(1);
	let pan = $state({ x: 0, y: 0 });
	let src = $state<string | null>(null);
	let full = $state(false);
	let failed = $state(false);
	let closeButton = $state<HTMLElement>();
	let drag: { x: number; y: number; px: number; py: number } | null = null;

	const current = $derived(items[index] as Transfer | undefined);

	// Thumbnail first, then the full picture when there is one.
	$effect(() => {
		const item = current;
		if (!item) return;
		let alive = true;
		untrack(() => {
			src = null;
			full = false;
			failed = false;
			zoom = 1;
			pan = { x: 0, y: 0 };
		});
		// Untracked: the thumbnail cache must not re-run this effect.
		untrack(() => {
			void transfers.thumb(item.id).then((thumb) => {
				if (alive && !full && thumb) src = thumb;
			});
			if (fullAvailable(item)) {
				void transfers
					.image(item.id)
					.then((url) => {
						if (!alive) return;
						src = url;
						full = true;
					})
					.catch(() => {
						if (alive && !src) failed = true;
					});
			}
		});
		return () => {
			alive = false;
		};
	});

	onMount(() => closeButton?.querySelector('button')?.focus());

	function go(dir: 1 | -1): void {
		index = paged(index, items.length, dir);
	}
	function zoomBy(dir: 1 | -1): void {
		zoom = zoomed(zoom, dir);
		if (zoom <= 1) pan = { x: 0, y: 0 };
	}
	function reset(): void {
		zoom = 1;
		pan = { x: 0, y: 0 };
	}

	function onkeydown(e: KeyboardEvent): void {
		const keys: Record<string, () => void> = {
			Escape: onclose,
			ArrowLeft: () => go(-1),
			ArrowRight: () => go(1),
			'+': () => zoomBy(1),
			'=': () => zoomBy(1),
			'-': () => zoomBy(-1),
			'0': reset
		};
		const run = keys[e.key];
		if (!run || e.ctrlKey || e.metaKey || e.altKey) return;
		e.preventDefault();
		e.stopPropagation();
		run();
	}

	function onwheel(e: WheelEvent): void {
		e.preventDefault();
		zoomBy(e.deltaY < 0 ? 1 : -1);
	}

	function onpointerdown(e: PointerEvent): void {
		if (zoom <= 1) return;
		drag = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y };
		(e.currentTarget as Element).setPointerCapture(e.pointerId);
	}
	function onpointermove(e: PointerEvent): void {
		if (!drag) return;
		pan = { x: drag.px + e.clientX - drag.x, y: drag.py + e.clientY - drag.y };
	}
	function onpointerup(): void {
		drag = null;
	}
</script>

<svelte:window {onkeydown} />

<div class="viewer" role="dialog" aria-modal="true" aria-label={t('viewer.title')}>
	<header>
		<div class="title">
			<span class="name" dir="auto">{current?.file_name ?? ''}</span>
			<span class="count">
				{t('viewer.position', { current: index + 1, total: items.length })}
			</span>
		</div>
		<IconButton
			icon="back"
			label={t('viewer.prev')}
			disabled={index === 0}
			onclick={() => go(-1)}
		/>
		<IconButton
			icon="forward"
			label={t('viewer.next')}
			disabled={index >= items.length - 1}
			onclick={() => go(1)}
		/>
		<IconButton icon="zoom-out" label={t('viewer.zoom_out')} onclick={() => zoomBy(-1)} />
		<button type="button" class="zoom" onclick={reset} aria-label={t('viewer.zoom_reset')}>
			{Math.round(zoom * 100)}%
		</button>
		<IconButton icon="zoom-in" label={t('viewer.zoom_in')} onclick={() => zoomBy(1)} />
		{#if current && onaction && fullAvailable(current)}
			<IconButton
				icon="external-link"
				label={t('files.open')}
				onclick={() => current && onaction?.(current, 'open')}
			/>
		{/if}
		<span bind:this={closeButton} tabindex="-1" class="close-wrap">
			<IconButton icon="close" label={t('viewer.close')} onclick={onclose} />
		</span>
	</header>
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="stage"
		class:grab={zoom > 1}
		{onwheel}
		{onpointerdown}
		{onpointermove}
		{onpointerup}
		onpointercancel={onpointerup}
	>
		{#if src}
			<img
				{src}
				alt={current?.file_name ?? ''}
				class:blurry={!full}
				draggable="false"
				style:transform="translate({pan.x}px, {pan.y}px) scale({zoom})"
			/>
		{:else if failed}
			<p class="note">{t('viewer.unavailable')}</p>
		{/if}
		{#if current && !full && !fullAvailable(current)}
			<p class="note bottom">{t('viewer.preview_only')}</p>
		{/if}
	</div>
</div>

<style>
	.viewer {
		position: fixed;
		inset: 0;
		z-index: var(--z-dialog);
		display: flex;
		flex-direction: column;
		background: color-mix(in srgb, #000 88%, transparent);
		color: #fff;
	}
	header {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		padding: var(--space-2) var(--space-3);
	}
	header :global(button) {
		color: #fff;
	}
	.title {
		display: grid;
		flex: 1;
		min-inline-size: 0;
	}
	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		opacity: 0.7;
		font-size: var(--text-sm);
	}
	.zoom {
		min-inline-size: 4rem;
		padding: var(--space-1);
		border: none;
		border-radius: var(--radius-sm);
		background: transparent;
		font: inherit;
		font-size: var(--text-sm);
		cursor: pointer;
	}
	.close-wrap {
		outline: none;
	}
	.stage {
		position: relative;
		display: grid;
		/* One cell the size of the stage: an auto row grows to a tall
		   picture, and its 100% max size then means the picture's own. */
		grid-template: minmax(0, 1fr) / minmax(0, 1fr);
		flex: 1;
		place-items: center;
		min-block-size: 0;
		overflow: hidden;
		touch-action: none;
	}
	.stage.grab {
		cursor: grab;
	}
	img {
		max-inline-size: 100%;
		max-block-size: 100%;
		object-fit: contain;
		transition: transform var(--dur-fast) var(--ease-out);
		user-select: none;
	}
	img.blurry {
		filter: blur(2px);
	}
	.note {
		margin: 0;
		opacity: 0.8;
	}
	.bottom {
		position: absolute;
		inset-block-end: var(--space-4);
		padding: var(--space-1) var(--space-3);
		border-radius: var(--radius-full);
		background: color-mix(in srgb, #000 60%, transparent);
		font-size: var(--text-sm);
	}
</style>
