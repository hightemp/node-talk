<script lang="ts">
	// A file in the chat (T-805): name, size, state or live progress with
	// speed and ETA, and the buttons the current state allows.
	import { untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Transfer } from '#lib/ipc/backend.ts';
	import { Button, IconButton, Progress } from '#lib/ui/index.ts';
	import { FILE_ACTION_UI } from './actions.ts';
	import { fullAvailable, isPicture } from './viewer.ts';
	import {
		eta,
		fileActions,
		fileIcon,
		formatBytes,
		formatDuration,
		statusKey,
		type FileAction
	} from './progress.ts';

	interface Props {
		transfer: Transfer;
		/** Smoothed speed in bytes/s, while running. */
		rate: number | null;
		onaction: (transfer: Transfer, action: FileAction) => void;
		/** Loads the thumbnail data URL (T-909). */
		loadThumb?: (id: string) => Promise<string | null>;
		/** Opens the picture in the image viewer. */
		onview?: (transfer: Transfer) => void;
	}

	let { transfer, rate, onaction, loadThumb, onview }: Props = $props();

	let thumb = $state<string | null>(null);
	$effect(() => {
		const id = transfer.id;
		if (!transfer.has_thumb || !loadThumb) return;
		let alive = true;
		// Untracked: the store's thumbnail cache must not re-run this.
		untrack(() => {
			void loadThumb(id).then((url) => {
				if (alive) thumb = url;
			});
		});
		return () => {
			alive = false;
		};
	});
	const viewable = $derived(
		!!onview && (thumb !== null || (isPicture(transfer) && fullAvailable(transfer)))
	);
	const ratio = $derived(
		transfer.width && transfer.height ? `${transfer.width} / ${transfer.height}` : undefined
	);

	/** Shown as labelled buttons; the rest are icon buttons. */
	const TEXT_ACTIONS: FileAction[] = ['accept', 'reject', 'open'];

	const locale = $derived(i18n.locale);
	const size = $derived(formatBytes(transfer.file_size, locale));
	const status = $derived(statusKey(transfer));
	const actions = $derived(fileActions(transfer));
	const running = $derived(transfer.state === 'active' || transfer.state === 'paused');
	const fraction = $derived(
		transfer.file_size > 0 ? transfer.bytes_done / transfer.file_size : running ? 0 : 1
	);
	const left = $derived(transfer.state === 'active' ? eta(transfer, rate) : null);
	const meta = $derived.by(() => {
		if (!running) return [size, status ? t(status) : ''].filter(Boolean);
		const parts = [
			t('files.progress', { done: formatBytes(transfer.bytes_done, locale), total: size })
		];
		if (transfer.state === 'paused') parts.push(t('files.paused'));
		else {
			if (rate) parts.push(t('files.speed', { speed: formatBytes(rate, locale) }));
			if (left !== null) parts.push(t('files.eta', { time: formatDuration(left, locale) }));
		}
		return parts;
	});
</script>

<div
	class="file"
	class:failed={transfer.state === 'failed'}
	role="group"
	aria-label={t('files.card', { name: transfer.file_name, size })}
>
	{#if thumb}
		<button
			type="button"
			class="preview"
			style:aspect-ratio={ratio}
			onclick={() => onview?.(transfer)}
			disabled={!onview}
			aria-label={t('viewer.open', { name: transfer.file_name })}
		>
			<img src={thumb} alt="" draggable="false" />
		</button>
	{/if}
	<div class="top">
		{#if viewable && !thumb}
			<button
				type="button"
				class="icon as-button"
				onclick={() => onview?.(transfer)}
				aria-label={t('viewer.open', { name: transfer.file_name })}
			>
				<Icon name={fileIcon(transfer)} size="lg" />
			</button>
		{:else}
			<span class="icon"><Icon name={fileIcon(transfer)} size="lg" /></span>
		{/if}
		<div class="text">
			<span class="name" title={transfer.file_name} dir="auto">{transfer.file_name}</span>
			<span class="meta" data-testid="file-meta">
				{#each meta as part, i (i)}<span>{part}</span>{/each}
			</span>
		</div>
	</div>
	{#if running}
		<Progress
			value={fraction}
			label={t('files.progress_label', { name: transfer.file_name })}
		/>
	{/if}
	{#if transfer.caption}
		<p class="caption" dir="auto">{transfer.caption}</p>
	{/if}
	{#if actions.length}
		<div class="actions">
			{#each actions as a (a)}
				{#if TEXT_ACTIONS.includes(a)}
					<Button
						size="sm"
						variant={a === 'accept'
							? 'primary'
							: a === 'reject'
								? 'ghost'
								: 'secondary'}
						icon={a === 'reject' ? undefined : FILE_ACTION_UI[a].icon}
						onclick={() => onaction(transfer, a)}
					>
						{t(FILE_ACTION_UI[a].label)}
					</Button>
				{:else}
					<IconButton
						size="sm"
						icon={FILE_ACTION_UI[a].icon}
						label={t(FILE_ACTION_UI[a].label)}
						tone={a === 'cancel' ? 'danger' : 'default'}
						onclick={() => onaction(transfer, a)}
					/>
				{/if}
			{/each}
		</div>
	{/if}
</div>

<style>
	.file {
		display: grid;
		gap: var(--space-2);
		inline-size: 320px;
		max-inline-size: 100%;
		min-inline-size: 0;
		user-select: none;
	}
	.top {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-inline-size: 0;
	}
	.icon {
		display: inline-grid;
		flex: none;
		place-items: center;
		inline-size: 40px;
		block-size: 40px;
		border-radius: var(--radius-md);
		background: var(--surface-1);
		color: var(--accent);
	}
	.preview {
		display: block;
		inline-size: 100%;
		max-block-size: 320px;
		padding: 0;
		overflow: hidden;
		border: none;
		border-radius: var(--radius-md);
		background: var(--surface-1);
		cursor: zoom-in;
	}
	.preview img {
		display: block;
		inline-size: 100%;
		block-size: 100%;
		object-fit: cover;
	}
	.as-button {
		border: none;
		cursor: zoom-in;
	}
	.failed .icon {
		color: var(--danger);
	}
	.text {
		display: grid;
		min-inline-size: 0;
	}
	.name {
		overflow: hidden;
		font-weight: var(--weight-bold);
		text-overflow: ellipsis;
		white-space: nowrap;
		user-select: text;
	}
	.meta {
		overflow: hidden;
		color: var(--text-muted);
		font-size: var(--text-sm);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta > span + span::before {
		content: ' · ';
	}
	.failed .meta {
		color: var(--danger);
	}
	.caption {
		margin: 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		user-select: text;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1);
	}
</style>
