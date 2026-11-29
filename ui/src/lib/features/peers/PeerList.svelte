<script lang="ts">
	// Peer list (T-801, FR-U8): search, filters, presence tooltip, unread,
	// pin/mute markers and one menu for right-click and the "more" button.
	import { onMount, untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import type { HealthStore, PeersStore } from '#lib/stores/index.svelte.ts';
	import NetworkDiagnostics from '#lib/features/health/NetworkDiagnostics.svelte';
	import {
		Avatar,
		Badge,
		Banner,
		Button,
		ContextMenu,
		EmptyState,
		IconButton,
		Input,
		Menu,
		Tooltip
	} from '#lib/ui/index.ts';
	import PeerDialogs from './PeerDialogs.svelte';
	import { PeerDialogState, createPeerActions } from './actions.svelte.ts';
	import {
		PEER_FILTERS,
		filterPeers,
		peerMenu,
		presenceLines,
		relativeTime,
		shownName,
		type PeerFilter
	} from './peers.ts';

	interface Props {
		peers: PeersStore;
		selected: string | null;
		onopen: (peerId: string) => void;
		/** Opens "add by IP" (T-810); the button hides without it. */
		onadd?: () => void;
		/** Discovery state for the banner and the empty state (T-814). */
		health?: HealthStore;
		/** Opens Settings → Network. */
		onnetwork?: () => void;
	}

	let { peers, selected, onopen, onadd, health, onnetwork }: Props = $props();
	const discoveryError = $derived(
		health?.status?.discovery.state === 'failed' ? health.status.discovery.error : null
	);

	const FILTER_LABELS = {
		all: 'peers.filter_all',
		online: 'peers.filter_online',
		unread: 'peers.filter_unread',
		blocked: 'peers.filter_blocked'
	} as const;

	let query = $state('');
	let filter = $state<PeerFilter>('all');
	let now = $state(Math.floor(Date.now() / 1000));
	let list = $state<HTMLUListElement>();

	const visible = $derived(filterPeers(peers.sorted, query, filter, (id) => peers.unread(id)));

	onMount(() => {
		const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 30_000);
		return () => clearInterval(timer);
	});

	const dialogs = new PeerDialogState();
	const actions = createPeerActions(
		untrack(() => peers),
		dialogs
	);

	function subtitle(p: PeerView): string {
		if (p.trust === 'blocked') return t('peers.blocked');
		if (p.trust === 'unknown')
			return t(p.online ? 'peers.wants_to_connect' : 'peers.not_trusted');
		if (p.online) return t('peers.online');
		return p.last_seen ? relativeTime(p.last_seen, now, i18n.locale) : '';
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

	{#if discoveryError !== null}
		<div class="banner">
			<Banner
				kind="warning"
				title={t('health.discovery_down_title')}
				description={t('health.discovery_down_hint', { error: discoveryError })}
			>
				{#snippet actions()}
					{#if onadd}
						<Button size="sm" icon="add-peer" onclick={onadd}>{t('peers.add')}</Button>
					{/if}
					{#if onnetwork}
						<Button size="sm" variant="ghost" onclick={onnetwork}>
							{t('health.network_settings')}
						</Button>
					{/if}
				{/snippet}
			</Banner>
		</div>
	{/if}
	{#if peers.sorted.length === 0}
		<EmptyState icon="peer" title={t('peers.empty_title')} description={t('peers.empty_hint')}>
			{#snippet action()}
				{#if onadd}
					<Button icon="add-peer" onclick={onadd}>{t('peers.add')}</Button>
				{/if}
				{#if health?.status}
					<div class="diag"><NetworkDiagnostics status={health.status} /></div>
				{/if}
			{/snippet}
		</EmptyState>
	{:else if visible.length === 0}
		<p class="nomatch">{t('peers.no_match')}</p>
	{:else}
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<ul bind:this={list} onkeydown={onListKey} aria-label={t('peers.list')}>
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
									<!-- Hover detail only: the row button already says the
									     presence, so the avatar is not an extra Tab stop. -->
									<span {...props} tabindex="-1" class="avatar">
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
										<!-- Spoken separators: a screen reader joins these
										     spans with no space otherwise (T-1301). -->
										{#if p.pinned}<Icon name="pin" size="sm" /><span
												class="sr-only"
											>
												, {t('peers.pinned')}
											</span>{/if}
										{#if p.muted}<Icon name="mute" size="sm" /><span
												class="sr-only"
											>
												, {t('peers.muted')}
											</span>{/if}
										{#if p.outdated}<span class="sr-only">, </span><Badge
												tone="neutral"
											>
												{t('peers.outdated')}
											</Badge>{/if}
									</span>
									<span class="sr-only">, </span>
									<span class="sub" class:attention={p.trust === 'unknown'}>
										{subtitle(p)}
									</span>
								</span>
								{#if unread > 0}<Badge>
										<span aria-hidden="true">{unread}</span><span
											class="sr-only"
										>
											, {t('nav.unread_count', { n: unread })}
										</span>
									</Badge>{/if}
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

<PeerDialogs {peers} {dialogs} />

<style>
	.banner {
		padding: 0 var(--space-3) var(--space-2);
	}
	.diag {
		margin-block-start: var(--space-4);
		padding: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
	}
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
		/* Wrap, not scroll: longer labels (Russian) in a narrow list showed
		   a horizontal scrollbar on Windows and cut the last chip (T-1305). */
		flex-wrap: wrap;
		gap: var(--space-1);
		padding: var(--space-2);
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
		/* Also readable on the selected row's accent tint (T-1301). */
		color: color-mix(in srgb, var(--accent) 75%, var(--text));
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
