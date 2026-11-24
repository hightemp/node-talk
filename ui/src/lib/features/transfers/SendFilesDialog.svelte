<script lang="ts">
	// Pre-send preview (T-806): the staged files with sizes, remove buttons
	// and a caption that follows the files as a message.
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Outbox } from '#lib/stores/index.svelte.ts';
	import { Button, Dialog, IconButton, Textarea, toasts } from '#lib/ui/index.ts';
	import { formatBytes, iconFor } from './progress.ts';

	interface Props {
		outbox: Outbox;
		/** Peer this view belongs to; the dialog opens only for it. */
		peerId: string;
		name: string;
	}

	let { outbox, peerId, name }: Props = $props();

	let sending = $state(false);
	const mine = $derived(outbox.peerId === peerId && outbox.files.length > 0);
	const total = $derived(outbox.files.reduce((n, f) => n + f.size, 0));

	async function send(): Promise<void> {
		sending = true;
		try {
			await outbox.send();
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		} finally {
			sending = false;
		}
	}

	function onkeydown(e: KeyboardEvent): void {
		if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
			e.preventDefault();
			void send();
		}
	}
</script>

{#if mine}
	<Dialog
		open
		title={t('send_files.title', { count: outbox.files.length, name })}
		onclose={() => outbox.clear()}
	>
		<ul class="files">
			{#each outbox.files as f (f.path)}
				<li>
					<Icon name={iconFor(f.name)} />
					<span class="name" title={f.path}>{f.name}</span>
					<span class="size">{formatBytes(f.size, i18n.locale)}</span>
					<IconButton
						size="sm"
						icon="close"
						label={t('send_files.remove', { name: f.name })}
						tooltip={false}
						onclick={() => outbox.remove(f.path)}
					/>
				</li>
			{/each}
		</ul>
		<p class="total">{t('send_files.total', { size: formatBytes(total, i18n.locale) })}</p>
		<Textarea
			label={t('send_files.caption')}
			placeholder={t('send_files.caption_hint')}
			bind:value={outbox.caption}
			maxRows={4}
			{onkeydown}
		/>
		{#snippet footer()}
			<Button variant="ghost" onclick={() => outbox.clear()}>{t('common.cancel')}</Button>
			<Button variant="primary" icon="send" loading={sending} onclick={() => void send()}>
				{t('send_files.send')}
			</Button>
		{/snippet}
	</Dialog>
{/if}

<style>
	.files {
		display: grid;
		gap: var(--space-1);
		max-block-size: 40vh;
		margin: 0 0 var(--space-2);
		padding: 0;
		overflow-y: auto;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-1) var(--space-2);
		border-radius: var(--radius-md);
		background: var(--surface-2);
		color: var(--text-muted);
	}
	.name {
		flex: 1;
		overflow: hidden;
		color: var(--text);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.size {
		font-size: var(--text-sm);
		white-space: nowrap;
	}
	.total {
		margin: 0 0 var(--space-3);
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
</style>
