<script lang="ts">
	// "What's new" once after an update (T-1210, FR-UP10).
	import { t } from '#lib/i18n/index.ts';
	import { Button, Dialog } from '#lib/ui/index.ts';
	import type { UpdatesStore } from './store.svelte.ts';
	import { releaseUrl } from './updates.ts';

	interface Props {
		updates: UpdatesStore;
	}

	let { updates }: Props = $props();
	const current = $derived(updates.status?.current ?? '');
</script>

{#if updates.updatedFrom && current}
	<Dialog
		open
		title={t('updates.whats_new_title', { version: current })}
		onclose={() => (updates.updatedFrom = null)}
	>
		<p>{t('updates.whats_new', { from: updates.updatedFrom, version: current })}</p>
		{#snippet footer()}
			<Button variant="ghost" onclick={() => (updates.updatedFrom = null)}>
				{t('common.close')}
			</Button>
			<Button
				variant="primary"
				icon="external-link"
				onclick={() => void updates.openUrl(releaseUrl(current)).catch(() => {})}
			>
				{t('updates.release_notes')}
			</Button>
		{/snippet}
	</Dialog>
{/if}
