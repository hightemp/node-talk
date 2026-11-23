<script lang="ts">
	// Peer list (T-801, FR-U8): search, filters, presence tooltip, unread,
	// pin/mute markers and one menu for right-click and the "more" button.
	import { onMount } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import type { PeersStore } from '#lib/stores/index.svelte.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import {
		Avatar,
		Badge,
		Button,
		ContextMenu,
		Dialog,
		EmptyState,
		IconButton,
		Input,
		Menu,
		Tooltip,
		toasts
	} from '#lib/ui/index.ts';
	import {
		PEER_FILTERS,
		filterPeers,
		peerMenu,
		presenceLines,
		relativeTime,
		shownName,
		type PeerActions,
		type PeerFilter
	} from './peers.ts';

	interface Props {
		peers: PeersStore;
		selected: string | null;
		onopen: (peerId: string) => void;
		/** Opens "add by IP" (T-810); the button hides without it. */
		onadd?: () => void;
	}

	let { peers, selected, onopen, onadd }: Props = $props();

	const FILTER_LABELS = {
		all: 'peers.filter_all',
		online: 'peers.filter_online',
		unread: 'peers.filter_unread',
		blocked: 'peers.filter_blocked'
	} as const;

	let query = $state('');
	let filter = $state<PeerFilter>('all');
	let now = $state(Math.floor(Date.now() / 1000));
	let renaming = $state<PeerView | null>(null);
	let renameValue = $state('');
	let removing = $state<PeerView | null>(null);
	let list = $state<HTMLUListElement>();

	const visible = $derived(filterPeers(peers.sorted, query, filter, (id) => peers.unread(id)));

	onMount(() => {
		const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 30_000);
		return () => clearInterval(timer);
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	const actions: PeerActions = {
		rename: (p) => {
			renameValue = shownName(p);
			renaming = p;
		},
		setPinned: (p, pinned) => void peers.setFlags(p.id, { pinned }).catch(fail),
		setMuted: (p, muted) => void peers.setFlags(p.id, { muted }).catch(fail),
		copySafetyCode: (p) =>
			void (async () => {
				const code = await peers.safetyCode(p.id);
				if (code) await copyText(code);
			})().catch(fail),
		setTrust: (p, trust) => void peers.setTrust(p.id, trust).catch(fail),
		remove: (p) => (removing = p)
	};

	function subtitle(p: PeerView): string {
		if (p.trust === 'blocked') return t('peers.blocked');
		if (p.trust === 'unknown')
			return t(p.online ? 'peers.wants_to_connect' : 'peers.not_trusted');
		if (p.online) return t('peers.online');
		return p.last_seen ? relativeTime(p.last_seen, now, i18n.locale) : '';
	}

	function saveRename(e: SubmitEvent): void {
		e.preventDefault();
		const p = renaming;
		if (!p) return;
		const name = renameValue.trim();
		renaming = null;
		// Empty or the peer's own nick: fall back to the nick.
		void peers.rename(p.id, name && name !== p.nickname ? name : null).catch(fail);
	}

	function confirmRemove(): void {
		const p = removing;
		removing = null;
		if (p) void peers.remove(p.id).catch(fail);
	}

	function onListKey(e: KeyboardEvent): void {
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
		const buttons = [...(list?.querySelectorAll<HTMLButtonElement>('button.main') ?? [])];
		const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
		if (i === -1) return;
		e.preventDefault();
		buttons[
			Math.max(0, Math.min(buttons.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))
		]?.focus();
	}

	function onFilterKey(e: KeyboardEvent): void {
		const dir = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!dir) return;
		e.preventDefault();
		const rtl = document.documentElement.dir === 'rtl' ? -1 : 1;
		const i = PEER_FILTERS.indexOf(filter);
		filter = PEER_FILTERS[(i + dir * rtl + PEER_FILTERS.length) % PEER_FILTERS.length];
		(e.currentTarget as HTMLElement)
			.querySelector<HTMLElement>(`[data-filter="${filter}"]`)
			?.focus();
	}
</script>

<div class="peers">
	<div class="head">
		<Input
			type="search"
			label={t('peers.search')}
			hideLabel
			placeholder={t('peers.search')}
			bind:value={query}
			autocomplete="off"
			spellcheck={false}
		/>
		{#if onadd}
			<IconButton icon="add-peer" label={t('peers.add')} onclick={onadd} />
		{/if}
	</div>
	<div
		class="filters"
		role="radiogroup"
		aria-label={t('peers.filter')}
		tabindex="-1"
		onkeydown={onFilterKey}
	>
		{#each PEER_FILTERS as f (f)}
			<button
				type="button"
				role="radio"
				data-filter={f}
				aria-checked={filter === f}
				tabindex={filter === f ? 0 : -1}
				onclick={() => (filter = f)}
			>
				{t(FILTER_LABELS[f])}
			</button>
		{/each}
	</div>

	{#if peers.sorted.length === 0}
		<EmptyState icon="peer" title={t('peers.empty_title')} description={t('peers.empty_hint')}>
			{#snippet action()}
				{#if onadd}
					<Button icon="add-peer" onclick={onadd}>{t('peers.add')}</Button>
				{/if}
			{/snippet}
		</EmptyState>
	{:else if visible.length === 0}
		<p class="nomatch">{t('peers.no_match')}</p>
	{:else}
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<ul bind:this={list} onkeydown={onListKey}>
			{#each visible as p (p.id)}
				{@const name = shownName(p)}
				{@const unread = peers.unread(p.id)}
				<li>
					<ContextMenu items={peerMenu(p, actions)}>
						<div
							class="row"
							class:current={selected === p.id}
							class:blocked={p.trust === 'blocked'}
						>
							<Tooltip
								text={presenceLines(p, now, i18n.locale).join('\n')}
								side="right"
							>
								{#snippet children(props)}
									<span {...props} class="avatar">
										<Avatar id={p.id} {name} online={p.online} />
									</span>
								{/snippet}
							</Tooltip>
							<button
								type="button"
								class="main"
								aria-current={selected === p.id ? 'true' : undefined}
								onclick={() => onopen(p.id)}
							>
								<span class="text">
									<span class="name">
										<span class="label">{name}</span>
										{#if p.pinned}<Icon name="pin" size="sm" />{/if}
										{#if p.muted}<Icon name="mute" size="sm" />{/if}
									</span>
									<span class="sub" class:attention={p.trust === 'unknown'}>
										{subtitle(p)}
									</span>
								</span>
								{#if unread > 0}<Badge>{unread}</Badge>{/if}
							</button>
							<span class="more">
								<Menu
									items={peerMenu(p, actions)}
									label={t('peers.more', { name })}
								>
									{#snippet trigger(props)}
										<IconButton
											{...props}
											icon="more"
											size="sm"
											label={t('peers.more', { name })}
											tooltip={false}
										/>
									{/snippet}
								</Menu>
							</span>
						</div>
					</ContextMenu>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<Dialog open={renaming !== null} title={t('peers.rename_title')} onclose={() => (renaming = null)}>
	<form id="peer-rename" onsubmit={saveRename}>
		<Input
			label={t('peers.rename_label')}
			bind:value={renameValue}
			hint={t('peers.rename_hint', { nick: renaming?.nickname ?? '' })}
		/>
	</form>
	{#snippet footer()}
		<Button onclick={() => (renaming = null)}>{t('common.cancel')}</Button>
		<Button variant="primary" type="submit" form="peer-rename">{t('common.save')}</Button>
	{/snippet}
</Dialog>

<Dialog
	open={removing !== null}
	title={t('peers.remove_title', { name: removing ? shownName(removing) : '' })}
	description={t('peers.remove_hint')}
	onclose={() => (removing = null)}
>
	{#snippet footer()}
		<Button onclick={() => (removing = null)}>{t('common.cancel')}</Button>
		<Button variant="danger" onclick={confirmRemove}>{t('peers.remove_confirm')}</Button>
	{/snippet}
</Dialog>

<style>
	.peers {
		display: flex;
		flex-direction: column;
		min-block-size: 0;
		block-size: 100%;
	}
	.head {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-2) 0;
	}
	.head > :global(:first-child) {
		flex: 1;
	}
	.filters {
		display: flex;
		gap: var(--space-1);
		padding: var(--space-2);
		overflow-x: auto;
		outline: none;
	}
	.filters button {
		padding: var(--space-1) var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-full);
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-sm);
		white-space: nowrap;
		cursor: pointer;
	}
	.filters button[aria-checked='true'] {
		border-color: transparent;
		background: var(--accent-soft);
		color: var(--text);
	}
	ul {
		flex: 1;
		margin: 0;
		padding: 0 var(--space-2) var(--space-2);
		overflow-y: auto;
		list-style: none;
	}
	.row {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-1);
		padding-inline-start: var(--space-2);
		border-radius: var(--radius-md);
	}
	.row:hover {
		background: var(--surface-2);
	}
	.row.current {
		background: var(--accent-soft);
	}
	.row.blocked {
		opacity: 0.7;
	}
	.avatar {
		display: inline-flex;
		cursor: pointer;
	}
	.main {
		display: flex;
		flex: 1;
		align-items: center;
		gap: var(--space-2);
		min-inline-size: 0;
		padding: var(--space-2);
		border: none;
		background: transparent;
		color: var(--text);
		font: inherit;
		text-align: start;
		cursor: pointer;
	}
	.text {
		display: grid;
		flex: 1;
		min-inline-size: 0;
	}
	.name {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		min-inline-size: 0;
		color: var(--text);
	}
	.name :global(svg) {
		flex: none;
		color: var(--text-muted);
	}
	.label,
	.sub {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.sub.attention {
		color: var(--accent);
	}
	.more {
		opacity: 0;
		padding-inline-end: var(--space-1);
	}
	.row:hover .more,
	.row:focus-within .more {
		opacity: 1;
	}
	@media (hover: none) {
		.more {
			opacity: 1;
		}
	}
	.nomatch {
		margin: var(--space-6) var(--space-4);
		color: var(--text-muted);
		text-align: center;
	}
</style>
