<script lang="ts">
	// "Share to NodeTalk" (T-1105): what another app shared, an editable
	// text and the peer to send it to. Sending opens that chat.
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import type { ShareInbox } from '#lib/stores/index.svelte.ts';
	import { formatBytes, iconFor } from '#lib/features/transfers/progress.ts';
	import { Avatar, Button, Dialog, EmptyState, Input, Textarea, toasts } from '#lib/ui/index.ts';
	import { shareTargets } from './share.ts';

	interface Props {
		share: ShareInbox;
		peers: PeerView[];
		onsent: (peerId: string) => void;
	}

	let { share, peers, onsent }: Props = $props();

	let text = $state('');
	let query = $state('');
	let target = $state<string | null>(null);
	let sending = $state(false);

	const pending = $derived(share.pending);
	const targets = $derived(shareTargets(peers, query));
	/** Searching only helps with a long list. */
	const searchable = $derived(shareTargets(peers, '').length > 6);

	// Every new share starts over with its own text.
	$effect.pre(() => {
		text = pending?.text ?? '';
		query = '';
		target = null;
	});

	const name = (p: PeerView) => p.display_name || p.nickname;

	async function send(): Promise<void> {
		if (!target) return;
		const peerId = target;
		sending = true;
		try {
			await share.send(peerId, text);
			onsent(peerId);
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		} finally {
			sending = false;
		}
	}
</script>

{#if pending}
	<Dialog open title={t('share.title')} onclose={() => share.dismiss()}>
		{#if pending.files.length}
			<ul class="files" aria-label={t('share.files', { count: pending.files.length })}>
				{#each pending.files as f (f.path)}
					<li>
						<Icon name={iconFor(f.name)} />
						<span class="name">{f.name}</span>
						<span class="size">{formatBytes(f.size, i18n.locale)}</span>
					</li>
				{/each}
			</ul>
		{/if}
		{#if pending.missing}
			<p class="missing" role="alert">{t('share.unreadable', { count: pending.missing })}</p>
		{/if}
		<Textarea
			label={t('share.message')}
			placeholder={pending.files.length ? t('send_files.caption_hint') : undefined}
			bind:value={text}
			maxRows={6}
		/>
		{#if searchable}
			<Input
				label={t('share.search')}
				hideLabel
				placeholder={t('share.search')}
				bind:value={query}
			/>
		{/if}
		{#if targets.length}
			<div class="targets" role="radiogroup" aria-label={t('share.to')}>
				{#each targets as p (p.id)}
					<button
						type="button"
						role="radio"
						aria-checked={target === p.id}
						class:selected={target === p.id}
						onclick={() => (target = p.id)}
					>
						<Avatar id={p.id} name={name(p)} online={p.online} size="sm" />
						<span class="name">{name(p)}</span>
						{#if !p.online}<span class="state">{t('share.offline')}</span>{/if}
					</button>
				{/each}
			</div>
		{:else if !query}
			<EmptyState icon="peer" title={t('share.none')} description={t('share.none_hint')} />
		{/if}
		{#snippet footer()}
			<Button variant="ghost" onclick={() => share.dismiss()}>{t('common.cancel')}</Button>
			<Button
				variant="primary"
				icon="send"
				disabled={!target || (!pending.files.length && !text.trim())}
				loading={sending}
				onclick={() => void send()}
			>
				{t('send_files.send')}
			</Button>
		{/snippet}
	</Dialog>
{/if}

<style>
	.files,
	.targets {
		display: grid;
		gap: var(--space-1);
		margin: 0 0 var(--space-2);
		padding: 0;
		overflow-y: auto;
		list-style: none;
	}
	.files {
		max-block-size: 25vh;
	}
	.targets {
		max-block-size: 35vh;
		margin-block-start: var(--space-2);
	}
	li,
	.targets button {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-inline-size: 0;
		padding: var(--space-1) var(--space-2);
		border-radius: var(--radius-md);
		background: var(--surface-2);
		color: var(--text-muted);
	}
	.targets button {
		min-block-size: 44px;
		border: 1px solid transparent;
		font: inherit;
		text-align: start;
		cursor: pointer;
	}
	.targets button.selected {
		border-color: var(--accent);
		color: var(--text);
	}
	.name {
		flex: 1;
		overflow: hidden;
		color: var(--text);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.missing {
		margin: 0 0 var(--space-2);
		color: var(--danger);
		font-size: var(--text-sm);
	}
	.size,
	.state {
		font-size: var(--text-sm);
		white-space: nowrap;
	}
</style>
