<script lang="ts">
	// Settings → Sharing (T-1505, PRD §5.4.1): the master switch (off by
	// default), the shared folders and who may open them. "Whole computer"
	// asks first and is desktop only (FR-SH1). Android first needs "all
	// files access" and deletes for good (T-1507).
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import { ApiErrorException } from '#lib/ipc/index.ts';
	import { watchStorage, type StorageAccess } from '#lib/features/files/storage.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { Button, Dialog, Switch } from '#lib/ui/index.ts';
	import type { SettingsStore } from '#lib/features/settings/store.svelte.ts';
	import type { ShareConfig, SharesApi } from './api.ts';
	import ShareEditor from './ShareEditor.svelte';
	import { folderName } from './rights.ts';

	interface Props {
		store: SettingsStore;
		api: SharesApi;
		/** Trusted peers. */
		peers: PeerView[];
		pickFolder?: () => Promise<string | null>;
		desktop: boolean;
		/** Android: access to shared storage by path. */
		storage?: StorageAccess;
		/** Row filter from the settings search. */
		show: (id: string) => boolean;
	}

	let { store, api, peers, pickFolder, desktop, storage, show }: Props = $props();

	let shares = $state<ShareConfig[]>([]);
	let editing = $state<ShareConfig | null>(null);
	let askWhole = $state(false);
	let removing = $state<ShareConfig | null>(null);
	let error = $state<string | undefined>();

	const enabled = $derived(store.flag('share.enabled'));

	// Unknown until checked; desktops always have it.
	let access = $state(true);

	onMount(() => {
		void reload();
		if (storage) return watchStorage(storage, (on) => (access = on));
	});

	async function allowAccess(): Promise<void> {
		try {
			await storage?.request();
		} catch (e) {
			error = message(e);
		}
	}

	async function reload(): Promise<void> {
		try {
			shares = await api.list();
		} catch (e) {
			error = message(e);
		}
	}

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	// Peers that lost our trust stay on a share but cannot open it (T-1605).
	const withAccess = (s: ShareConfig) =>
		s.peers.filter((p) => peers.some((x) => x.id === p.peer_id)).length;

	async function setEnabled(on: boolean): Promise<void> {
		error = undefined;
		try {
			await store.save('share.enabled', on ? '1' : '0');
		} catch (e) {
			error = message(e);
		}
	}

	const blank = (over: Partial<ShareConfig>): ShareConfig => ({
		id: '',
		name: '',
		whole_computer: false,
		root: '',
		// Android has no trash (FR-SH2).
		trash: desktop,
		created_at: 0,
		peers: [],
		...over
	});

	async function addFolder(): Promise<void> {
		error = undefined;
		let picked: string | null | undefined;
		try {
			picked = await pickFolder?.();
		} catch (e) {
			error =
				e instanceof ApiErrorException && e.kind === 'invalid_input'
					? t('sharing.folder_not_local')
					: message(e);
			return;
		}
		if (!picked) return;
		editing = blank({ name: folderName(picked), root: picked });
	}

	function addWhole(): void {
		askWhole = false;
		editing = blank({ name: t('sharing.whole_computer'), whole_computer: true });
	}

	async function save(share: ShareConfig): Promise<void> {
		await api.save(share);
		await reload();
	}

	async function remove(): Promise<void> {
		const s = removing;
		removing = null;
		if (!s) return;
		try {
			await api.remove(s.id);
			await reload();
		} catch (e) {
			error = message(e);
		}
	}
</script>

{#if show('sharing_enabled')}
	<div class="row" data-row="sharing_enabled">
		<Switch
			label={t('sharing.enabled')}
			description={t('sharing.enabled_hint')}
			checked={enabled}
			onchange={(on: boolean) => void setEnabled(on)}
		/>
	</div>
{/if}
{#if show('shares')}
	<div class="row" data-row="shares">
		<h3 id="sharing-list">{t('sharing.shares')}</h3>
		{#if shares.length}
			<ul class="shares" aria-labelledby="sharing-list">
				{#each shares as s (s.id)}
					<li>
						<div class="text">
							<span class="name">{s.name}</span>
							<span class="path">
								{s.whole_computer ? t('sharing.whole_computer') : s.root}
							</span>
							<span class="peers">
								{withAccess(s)
									? t('sharing.peers_count', { count: withAccess(s) })
									: t('sharing.no_peers')}
							</span>
						</div>
						<Button
							size="sm"
							variant="ghost"
							icon="edit"
							aria-label={t('sharing.edit', { name: s.name })}
							onclick={() => (editing = s)}
						/>
						<Button
							size="sm"
							variant="ghost"
							icon="delete"
							aria-label={t('sharing.remove', { name: s.name })}
							onclick={() => (removing = s)}
						/>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="muted">{t('sharing.none')}</p>
		{/if}
		{#if !access}
			<div class="access">
				<p>{t('sharing.storage_needed')}</p>
				<Button size="sm" variant="primary" onclick={() => void allowAccess()}>
					{t('sharing.storage_allow')}
				</Button>
			</div>
		{/if}
		<div class="actions">
			{#if pickFolder}
				<Button
					size="sm"
					icon="folder-open"
					disabled={!access}
					onclick={() => void addFolder()}
				>
					{t('sharing.add_folder')}
				</Button>
			{/if}
			{#if desktop}
				<Button size="sm" icon="network" onclick={() => (askWhole = true)}>
					{t('sharing.add_whole')}
				</Button>
			{/if}
		</div>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
	</div>
{/if}

{#if editing}
	<ShareEditor
		share={editing}
		{peers}
		trashable={desktop}
		onsave={save}
		onclose={() => (editing = null)}
	/>
{/if}

<Dialog
	open={askWhole}
	title={t('sharing.whole_title')}
	description={t('sharing.whole_warning')}
	onclose={() => (askWhole = false)}
>
	{#snippet footer()}
		<Button onclick={() => (askWhole = false)}>{t('common.cancel')}</Button>
		<Button variant="danger" onclick={addWhole}>{t('sharing.whole_confirm')}</Button>
	{/snippet}
</Dialog>

<Dialog
	open={removing !== null}
	title={t('sharing.remove_title', { name: removing?.name ?? '' })}
	description={t('sharing.remove_hint')}
	onclose={() => (removing = null)}
>
	{#snippet footer()}
		<Button onclick={() => (removing = null)}>{t('common.cancel')}</Button>
		<Button variant="danger" onclick={() => void remove()}>
			{t('sharing.remove_confirm')}
		</Button>
	{/snippet}
</Dialog>

<style>
	.access {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
		margin-block: var(--space-2);
	}
	.access p {
		margin: 0;
	}
	.shares {
		display: grid;
		gap: var(--space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.text {
		display: grid;
		flex: 1;
		min-inline-size: 0;
	}
	.name {
		font-weight: 600;
	}
	.path,
	.peers {
		overflow: hidden;
		color: var(--text-muted);
		font-size: var(--text-sm);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-block-start: var(--space-2);
	}
	.muted {
		margin: 0;
		color: var(--text-muted);
	}
	.error {
		margin: 0;
		color: var(--danger);
	}
</style>
