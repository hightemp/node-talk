<script lang="ts">
	// "Update available" (T-1210, FR-UP10): release notes before install,
	// skip this version, install now or on quit (FR-UP8), or download by
	// hand where the package manager updates the app.
	import { t } from '#lib/i18n/index.ts';
	import { Banner, Button, Dialog, toasts } from '#lib/ui/index.ts';
	import type { UpdatesStore } from './store.svelte.ts';
	import { renderNotes } from './updates.ts';

	interface Props {
		updates: UpdatesStore;
	}

	let { updates }: Props = $props();

	type Note = 'transfers' | 'permission' | 'installing' | 'on_quit' | null;
	let note = $state<Note>(null);
	let busy = $state(false);
	const offer = $derived(updates.offer);

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	async function install(onQuit = false): Promise<void> {
		busy = true;
		try {
			const r = await updates.install(onQuit);
			if (r.on_quit) note = 'on_quit';
			else if (r.blocked === 'transfers_active') note = 'transfers';
			else if (r.blocked === 'needs_permission') note = 'permission';
			else if (r.started) note = 'installing';
		} catch (e) {
			fail(e);
		} finally {
			busy = false;
		}
	}

	function download(): void {
		const url = offer?.manual ? offer.notes_url : updates.info?.download_page;
		if (url) void updates.openUrl(url).catch(fail);
	}

	function close(): void {
		updates.dialogOpen = false;
		note = null;
	}
</script>

{#if updates.dialogOpen && offer}
	<Dialog open title={t('updates.title', { version: offer.version })} onclose={close}>
		{#if offer.critical}
			<Banner kind="warning" title={t('updates.critical')} />
		{/if}
		{#if offer.notes}
			<!-- Safe HTML: markdown-it with html off (T-1305: was raw Markdown). -->
			<!-- eslint-disable-next-line svelte/no-at-html-tags -->
			<div class="notes selectable">{@html renderNotes(offer.notes)}</div>
		{/if}
		{#if offer.notes_url}
			<Button
				variant="ghost"
				size="sm"
				icon="external-link"
				onclick={() => updates.openUrl(offer.notes_url ?? '').catch(fail)}
			>
				{t('updates.release_notes')}
			</Button>
		{/if}
		{#if offer.manual}
			<p class="hint">{t('updates.manual')}</p>
		{:else if updates.action === 'download'}
			<p class="hint">{t('updates.link_only')}</p>
		{/if}
		{#if note === 'transfers'}
			<Banner kind="info" title={t('updates.transfers_active')}>
				{#snippet actions()}
					<Button size="sm" onclick={() => void install(true)}>
						{t('updates.on_quit')}
					</Button>
				{/snippet}
			</Banner>
		{:else if note === 'permission'}
			<Banner kind="info" title={t('updates.needs_permission')} />
		{:else if note === 'installing'}
			<Banner kind="info" title={t('updates.installing')} />
		{:else if note === 'on_quit'}
			<Banner kind="info" title={t('updates.scheduled')} />
		{/if}
		{#snippet footer()}
			<Button variant="ghost" onclick={() => void updates.skip().catch(fail)}>
				{t('updates.skip')}
			</Button>
			<Button variant="ghost" onclick={close}>{t('updates.later')}</Button>
			{#if updates.action === 'install'}
				<Button
					variant="primary"
					icon="download"
					loading={busy}
					onclick={() => void install()}
				>
					{t('updates.install')}
				</Button>
			{:else}
				<Button variant="primary" icon="external-link" onclick={download}>
					{t('updates.download')}
				</Button>
			{/if}
		{/snippet}
	</Dialog>
{/if}

<style>
	.notes {
		max-block-size: 40vh;
		margin-block-end: var(--space-2);
		overflow-y: auto;
		overflow-wrap: anywhere;
	}
	.notes :global(p),
	.notes :global(ul) {
		margin-block: 0 var(--space-2);
	}
	.notes :global(ul) {
		padding-inline-start: var(--space-5);
	}
	.hint {
		margin: var(--space-2) 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
</style>
