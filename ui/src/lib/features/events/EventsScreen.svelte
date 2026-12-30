<script lang="ts">
	// Event log (T-808): virtualized list laid out as a table, filters by
	// level, kind and peer (in the core) plus text (here), and export.
	import { onMount, untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { formatDate } from '#lib/i18n/format.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { ExportFormat } from '#lib/ipc/bindings.ts';
	import type { LogEvent } from '#lib/ipc/backend.ts';
	import type { Stores } from '#lib/stores/index.svelte.ts';
	import { isTauri } from '#lib/stores/app.ts';
	import {
		Button,
		EmptyState,
		Input,
		Menu,
		Select,
		VirtualList,
		toasts,
		type MenuEntry
	} from '#lib/ui/index.ts';
	import { withNativePickers, type FilePickers } from '#lib/features/transfers/actions.ts';
	import { EVENT_KINDS, exportFileName, kindLabel, matchesQuery } from './events.ts';

	interface Props {
		stores: Stores;
		pickSavePath?: FilePickers['pickSavePath'];
	}

	let { stores, pickSavePath }: Props = $props();

	const LEVELS = ['all', 'info', 'warn', 'error'] as const;
	type LevelChoice = (typeof LEVELS)[number];
	const LEVEL_LABELS = {
		all: 'events.level_all',
		info: 'events.level_info',
		warn: 'events.level_warn',
		error: 'events.level_error'
	} as const;
	const LEVEL_NAMES = {
		info: 'events.level_name_info',
		warn: 'events.level_name_warn',
		error: 'events.level_name_error'
	} as const;
	const LEVEL_ICONS = { info: 'info', warn: 'key-changed', error: 'status-failed' } as const;
	/** Select needs a non-empty value for "any". */
	const ANY = '*';

	const events = untrack(() => stores.events);
	const pickers = untrack(() => withNativePickers({ pickSavePath }, isTauri()));

	let query = $state('');
	const level = $derived<LevelChoice>(events.filter.level ?? 'all');
	const kind = $derived(events.filter.kind ?? ANY);
	const peer = $derived(events.filter.peer_id ?? ANY);

	const peerName = (id: string) => {
		const p = stores.peers.get(id);
		return p ? p.display_name || p.nickname : undefined;
	};
	const rows = $derived(events.items.filter((e) => matchesQuery(e, query, peerName)));
	const filtered = $derived(
		!!query.trim() || !!events.filter.kind || !!events.filter.peer_id || !!events.filter.level
	);

	const kindOptions = $derived([
		{ value: ANY, label: t('events.kind_all') },
		...EVENT_KINDS.map((k) => ({ value: k, label: kindLabel(k) }))
	]);
	const peerOptions = $derived([
		{ value: ANY, label: t('events.peer_all') },
		...stores.peers.sorted.map((p) => ({ value: p.id, label: p.display_name || p.nickname }))
	]);

	onMount(() => {
		void events.load().catch(() => {});
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	function update(patch: Partial<typeof events.filter>): void {
		void events.setFilter({ ...$state.snapshot(events.filter), ...patch }).catch(fail);
	}

	const setKind = (v: string) => update({ kind: v === ANY ? null : v });
	const setPeer = (v: string) => update({ peer_id: v === ANY ? null : v });

	async function exportAs(format: ExportFormat): Promise<void> {
		const dest = await pickers.pickSavePath?.(exportFileName(format));
		if (!dest) return;
		try {
			const count = await events.exportTo(dest, format);
			toasts.push({ message: t('events.exported', { count }), kind: 'success' });
		} catch (e) {
			fail(e);
		}
	}

	const exportMenu: MenuEntry[] = [
		{ id: 'csv', label: t('events.export_csv'), onSelect: () => void exportAs('csv') },
		{ id: 'json', label: t('events.export_json'), onSelect: () => void exportAs('json') }
	];

	const time = (ts: number) =>
		formatDate(ts, i18n.locale, { dateStyle: 'short', timeStyle: 'medium' });

	function onLevelKey(e: KeyboardEvent): void {
		const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!step) return;
		e.preventDefault();
		const rtl = document.documentElement.dir === 'rtl' ? -1 : 1;
		const next = LEVELS[(LEVELS.indexOf(level) + step * rtl + LEVELS.length) % LEVELS.length];
		update({ level: next === 'all' ? null : next });
		(e.currentTarget as HTMLElement)
			.querySelector<HTMLElement>(`[data-value="${next}"]`)
			?.focus();
	}
</script>

<section class="events-screen" aria-labelledby="events-title">
	<header>
		<div class="title">
			<h1 id="events-title">{t('events.title')}</h1>
			<span class="count">{t('events.count', { count: rows.length })}</span>
			<span class="spacer"></span>
			<Menu items={exportMenu} label={t('events.export')}>
				{#snippet trigger(props)}
					<Button {...props} size="sm" icon="download" disabled={!pickers.pickSavePath}>
						{t('events.export')}
					</Button>
				{/snippet}
			</Menu>
		</div>
		<div class="tools">
			<Input
				type="search"
				label={t('events.search')}
				hideLabel
				placeholder={t('events.search')}
				bind:value={query}
				autocomplete="off"
			/>
			<div
				class="chips"
				role="radiogroup"
				aria-label={t('events.level')}
				tabindex="-1"
				onkeydown={onLevelKey}
			>
				{#each LEVELS as l (l)}
					<button
						type="button"
						role="radio"
						data-value={l}
						aria-checked={level === l}
						tabindex={level === l ? 0 : -1}
						onclick={() => update({ level: l === 'all' ? null : l })}
					>
						{t(LEVEL_LABELS[l])}
					</button>
				{/each}
			</div>
			<div class="select">
				<Select
					label={t('events.kind')}
					hideLabel
					options={kindOptions}
					value={kind}
					onchange={setKind}
				/>
			</div>
			<div class="select">
				<Select
					label={t('events.peer')}
					hideLabel
					options={peerOptions}
					value={peer}
					onchange={setPeer}
				/>
			</div>
		</div>
	</header>

	{#if events.items.length === 0 && !filtered}
		<EmptyState
			icon="events"
			title={t('events.empty_title')}
			description={t('events.empty_hint')}
		/>
	{:else if rows.length === 0}
		<p class="nomatch">{t('events.no_match')}</p>
	{:else}
		<div class="table">
			<div class="row head" aria-hidden="true">
				<span>{t('events.col_time')}</span>
				<span>{t('events.col_level')}</span>
				<span>{t('events.col_kind')}</span>
				<span>{t('events.col_peer')}</span>
				<span>{t('events.col_details')}</span>
			</div>
			<VirtualList
				items={rows}
				key={(e: LogEvent) => String(e.id)}
				estimate={36}
				label={t('events.table')}
			>
				{#snippet row(e: LogEvent)}
					<div class="row {e.level}" data-event={e.id}>
						<time datetime={new Date(e.ts * 1000).toISOString()}>{time(e.ts)}</time>
						<span class="level">
							<Icon name={LEVEL_ICONS[e.level]} size="sm" />
							{t(LEVEL_NAMES[e.level])}
						</span>
						<span class="kind">{kindLabel(e.kind)}</span>
						<span class="peer" title={e.peer_id ?? ''}>
							{e.peer_id ? (peerName(e.peer_id) ?? t('events.removed_peer')) : ''}
						</span>
						<span class="details" dir="auto">{e.text ?? ''}</span>
					</div>
				{/snippet}
			</VirtualList>
		</div>
	{/if}
</section>

<style>
	.events-screen {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
	header {
		display: grid;
		gap: var(--space-3);
		padding: var(--space-4) var(--space-4) var(--space-3);
		border-block-end: 1px solid var(--border);
	}
	.title {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
	}
	.spacer {
		flex: 1;
	}
	h1 {
		margin: 0;
		font-size: var(--text-xl);
	}
	.count {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
	}
	.tools > :global(:first-child) {
		flex: 1 1 200px;
	}
	.select {
		inline-size: 190px;
	}
	.chips {
		display: flex;
		gap: var(--space-1);
		outline: none;
	}
	.chips button {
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
	.chips button[aria-checked='true'] {
		border-color: transparent;
		background: var(--accent-soft);
		color: var(--text);
	}
	.table {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-block-size: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 11rem 8rem minmax(10rem, 14rem) minmax(6rem, 10rem) 1fr;
		gap: var(--space-3);
		align-items: center;
		padding: var(--space-2) var(--space-4);
		border-block-end: 1px solid var(--border);
		font-size: var(--text-sm);
	}
	.row > * {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.head {
		color: var(--text-muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	time,
	.peer {
		color: var(--text-muted);
	}
	.level {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
	}
	.warn .level {
		color: var(--warning);
	}
	.error .level {
		color: var(--danger);
	}
	.details {
		white-space: normal;
		overflow-wrap: anywhere;
		user-select: text;
	}
	.nomatch {
		margin: var(--space-6) var(--space-4);
		color: var(--text-muted);
		text-align: center;
	}
	@media (max-width: 720px) {
		.head {
			display: none;
		}
		.row {
			grid-template-columns: auto 1fr;
			gap: var(--space-1) var(--space-3);
		}
		.kind {
			font-weight: var(--weight-bold);
		}
		.details,
		.peer {
			grid-column: 1 / -1;
		}
	}
</style>
