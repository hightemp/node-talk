<script lang="ts">
	// Rename and remove dialogs for a peer (shared by list and chat header).
	import { t } from '#lib/i18n/index.ts';
	import type { PeersStore } from '#lib/stores/index.svelte.ts';
	import { Button, Dialog, Input } from '#lib/ui/index.ts';
	import { confirmRemove, saveRename, type PeerDialogState } from './actions.svelte.ts';
	import { shownName } from './peers.ts';

	let { peers, dialogs }: { peers: PeersStore; dialogs: PeerDialogState } = $props();
	const formId = `peer-rename-${Math.random().toString(36).slice(2)}`;
</script>

<Dialog
	open={dialogs.renaming !== null}
	title={t('peers.rename_title')}
	onclose={() => (dialogs.renaming = null)}
>
	<form
		id={formId}
		onsubmit={(e) => {
			e.preventDefault();
			saveRename(peers, dialogs);
		}}
	>
		<Input
			label={t('peers.rename_label')}
			bind:value={dialogs.renameValue}
			hint={t('peers.rename_hint', { nick: dialogs.renaming?.nickname ?? '' })}
		/>
	</form>
	{#snippet footer()}
		<Button onclick={() => (dialogs.renaming = null)}>{t('common.cancel')}</Button>
		<Button variant="primary" type="submit" form={formId}>{t('common.save')}</Button>
	{/snippet}
</Dialog>

<Dialog
	open={dialogs.removing !== null}
	title={t('peers.remove_title', { name: dialogs.removing ? shownName(dialogs.removing) : '' })}
	description={t('peers.remove_hint')}
	onclose={() => (dialogs.removing = null)}
>
	{#snippet footer()}
		<Button onclick={() => (dialogs.removing = null)}>{t('common.cancel')}</Button>
		<Button variant="danger" onclick={() => confirmRemove(peers, dialogs)}>
			{t('peers.remove_confirm')}
		</Button>
	{/snippet}
</Dialog>
