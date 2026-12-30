<script lang="ts">
	// One shared folder (T-1505): its name, "delete to trash" and, per
	// trusted peer, whether it has access and with which rights (FR-SH1,
	// FR-SH2). The core checks the folder, the peers and the rights.
	import { untrack } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import { Button, Checkbox, Dialog, Input } from '#lib/ui/index.ts';
	import type { ShareConfig } from './api.ts';
	import { DEFAULT_RIGHTS, RIGHTS, RIGHT_LABELS, ordered, type Right } from './rights.ts';

	interface Props {
		share: ShareConfig;
		/** Trusted peers that can be given access. */
		peers: PeerView[];
		/** The platform has a trash (Android has none, FR-SH2). */
		trashable?: boolean;
		onsave: (share: ShareConfig) => Promise<void>;
		onclose: () => void;
	}

	let { share, peers, trashable = true, onsave, onclose }: Props = $props();

	const initial = untrack(() => share);
	let name = $state(initial.name);
	let trash = $state(untrack(() => trashable) && initial.trash);
	let access = $state<Record<string, Right[]>>(
		Object.fromEntries(initial.peers.map((p) => [p.peer_id, ordered(p.rights)]))
	);
	let error = $state<string | undefined>();
	let busy = $state(false);
	let open = $state(true);
	const formId = $props.id();

	// Setting `open` does not fire the dialog's onclose, so the parent
	// would keep this editor mounted and the next Edit would not open it.
	function close(): void {
		open = false;
		onclose();
	}

	const shown = (p: PeerView) => p.display_name || p.nickname;

	function allow(peer: string, on: boolean): void {
		const next = { ...access };
		if (on) next[peer] = [...DEFAULT_RIGHTS];
		else delete next[peer];
		access = next;
	}

	function toggle(peer: string, right: Right, on: boolean): void {
		const now = (access[peer] ?? []).filter((r) => r !== right);
		access = { ...access, [peer]: ordered(on ? [...now, right] : now) };
	}

	async function save(): Promise<void> {
		busy = true;
		error = undefined;
		try {
			await onsave({
				...initial,
				name: name.trim(),
				trash,
				peers: Object.entries($state.snapshot(access)).map(([peer_id, rights]) => ({
					peer_id,
					rights
				}))
			});
			close();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<Dialog bind:open title={t('sharing.editor_title')} {onclose}>
	<form
		id={formId}
		class="editor"
		onsubmit={(e) => {
			e.preventDefault();
			void save();
		}}
	>
		<Input label={t('sharing.name')} bind:value={name} maxlength={100} />
		<p class="where">
			<span class="label">{t('sharing.folder')}</span>
			<span class="path">
				{initial.whole_computer ? t('sharing.whole_computer') : initial.root}
			</span>
		</p>
		{#if trashable}
			<Checkbox label={t('sharing.trash')} bind:checked={trash} />
		{:else}
			<p class="muted">{t('sharing.no_trash')}</p>
		{/if}

		<fieldset>
			<legend>{t('sharing.peers')}</legend>
			{#if !peers.length}
				<p class="muted">{t('sharing.no_trusted')}</p>
			{/if}
			{#each peers as p (p.id)}
				<div class="peer">
					<Checkbox
						label={t('sharing.access_for', { name: shown(p) })}
						checked={p.id in access}
						onchange={(on: boolean) => allow(p.id, on)}
					/>
					{#if access[p.id]}
						<div
							class="rights"
							role="group"
							aria-label={t('sharing.rights_of', { name: shown(p) })}
						>
							{#each RIGHTS as r (r)}
								<Checkbox
									label={t(RIGHT_LABELS[r])}
									checked={access[p.id].includes(r)}
									onchange={(on: boolean) => toggle(p.id, r, on)}
								/>
							{/each}
						</div>
					{/if}
				</div>
			{/each}
		</fieldset>
		{#if error}<p class="error" role="alert">{error}</p>{/if}
	</form>
	{#snippet footer()}
		<Button onclick={close}>{t('common.cancel')}</Button>
		<Button variant="primary" type="submit" form={formId} loading={busy}>
			{t('common.save')}
		</Button>
	{/snippet}
</Dialog>

<style>
	.editor {
		display: grid;
		gap: var(--space-3);
	}
	.where {
		display: grid;
		gap: var(--space-1);
		margin: 0;
	}
	.label {
		font-size: var(--text-sm);
		color: var(--text-muted);
	}
	.path {
		overflow-wrap: anywhere;
	}
	fieldset {
		display: grid;
		gap: var(--space-2);
		margin: 0;
		padding: 0;
		border: none;
	}
	legend {
		margin-block-end: var(--space-2);
		font-weight: 600;
	}
	.peer {
		display: grid;
		gap: var(--space-2);
	}
	.rights {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: var(--space-1) var(--space-3);
		padding-inline-start: var(--space-6);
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
