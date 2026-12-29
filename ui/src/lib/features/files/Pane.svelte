<script lang="ts">
	// One pane of the Files section (T-1506): location picker, breadcrumbs,
	// a sortable list of folders and files. Rows are listbox options:
	// click selects (Ctrl/⌘ adds, Shift extends), double-click or Enter
	// opens, Backspace goes up; rows can be dragged to the other pane.
	// The grid view (T-1509) shows thumbnails of pictures, asked only for
	// tiles in view; the list keeps icons.
	import { i18n, t } from '#lib/i18n/index.ts';
	import { formatDate } from '#lib/i18n/format.ts';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import { formatBytes } from '#lib/features/transfers/progress.ts';
	import type { View } from './api.ts';
	import { crumbs, wantsThumb, type Entry, type SortKey } from './location.ts';
	import { thumbKey, type PaneState } from './pane.svelte.ts';

	interface Props {
		pane: PaneState;
		/** "Left pane" / "Right pane". */
		label: string;
		/** Location picker options: `local:<path>` or `peer:<id>`. */
		sources: { value: string; label: string }[];
		active: boolean;
		onactivate: () => void;
		onsource: (value: string) => void;
		/** Keys the screen handles (F5, F6, F7, F2, Delete). */
		onkey: (e: KeyboardEvent) => void;
		/** Rows of the other pane were dropped here. */
		ondropped: () => void;
		/** Rows of this pane are being dragged. */
		ondrag: () => void;
		/** Thumbnails are on (Settings → Files). */
		thumbs?: boolean;
		/** The list/grid switch was used. */
		onview?: (view: View) => void;
	}

	let {
		pane,
		label,
		sources,
		active,
		onactivate,
		onsource,
		onkey,
		ondropped,
		ondrag,
		thumbs = true,
		onview
	}: Props = $props();

	const grid = $derived(pane.view === 'grid');

	interface Seen {
		e: Entry;
		/** Thumbnails wanted now (grid view, setting on). */
		on: boolean;
	}

	/** Asks for a tile's thumbnail while it is in view (T-1509). */
	function seen(node: HTMLElement, param: Seen) {
		let p = param;
		let visible = false;
		const ask = () => {
			const loc = pane.loc;
			if (!p.on || !loc || !wantsThumb(loc, p.e)) return;
			if (visible) void pane.thumb(p.e);
			else pane.thumbs.cancel(thumbKey(p.e));
		};
		const io = new IntersectionObserver(
			([hit]) => {
				visible = !!hit?.isIntersecting;
				ask();
			},
			{ root: list ?? null, rootMargin: '64px' }
		);
		io.observe(node);
		return {
			update(next: Seen) {
				p = next;
				ask();
			},
			destroy() {
				io.disconnect();
			}
		};
	}

	const src = (e: Entry) => (thumbs && grid ? pane.thumbs.get(thumbKey(e)) : null);

	/** Columns of the grid, for Up/Down. */
	function columns(): number {
		if (!grid || !list) return 1;
		return getComputedStyle(list).gridTemplateColumns.split(' ').filter(Boolean).length || 1;
	}

	const id = $props.id();
	let list = $state<HTMLElement>();
	let over = $state(false);
	const locale = $derived(i18n.locale);
	const path = $derived(pane.loc ? crumbs(pane.loc) : []);

	const icon = (e: Entry): IconName =>
		e.kind === 'dir' || e.kind === 'share' ? 'folder' : 'file';

	const COLUMNS: {
		key: SortKey;
		label: 'files_screen.name' | 'files_screen.size' | 'files_screen.modified';
	}[] = [
		{ key: 'name', label: 'files_screen.name' },
		{ key: 'size', label: 'files_screen.size' },
		{ key: 'mtime', label: 'files_screen.modified' }
	];

	function focusCursor(): void {
		const name = pane.cursor;
		if (name === null) return;
		const el = list?.querySelector<HTMLElement>(`[data-name="${CSS.escape(name)}"]`);
		el?.focus();
		el?.scrollIntoView({ block: 'nearest' });
	}

	async function openEntry(e: Entry): Promise<void> {
		if (await pane.open(e)) list?.focus();
	}

	function keydown(e: KeyboardEvent): void {
		const cur = pane.entry(pane.cursor);
		const nav: Record<string, () => void> = {
			ArrowDown: () => pane.step(columns()),
			ArrowUp: () => pane.step(-columns()),
			...(grid ? { ArrowRight: () => pane.step(1), ArrowLeft: () => pane.step(-1) } : {}),
			Home: () => pane.step(-Infinity),
			End: () => pane.step(Infinity),
			Enter: () => {
				if (cur) void openEntry(cur);
			},
			Backspace: () => void pane.up().then(() => list?.focus()),
			' ': () => {
				if (cur) pane.click(cur.name, { toggle: true });
			}
		};
		const run = nav[e.key];
		if (run && !e.ctrlKey && !e.metaKey && !e.altKey) {
			e.preventDefault();
			run();
			queueMicrotask(focusCursor);
			return;
		}
		onkey(e);
	}
</script>

<section
	class="pane"
	class:active
	aria-label={label}
	onfocusin={onactivate}
	onpointerdown={onactivate}
>
	<div class="head">
		<label class="source">
			<span class="sr-only">{t('files_screen.location')}</span>
			<select value={pane.source} onchange={(e) => onsource(e.currentTarget.value)}>
				{#each sources as s (s.value)}
					<option value={s.value}>{s.label}</option>
				{/each}
			</select>
		</label>
		<div class="bar">
			<nav class="crumbs" aria-label={t('files_screen.path', { pane: label })}>
				{#each path as c, i (i)}
					{#if i > 0}<span class="sep" aria-hidden="true">›</span>{/if}
					<button
						type="button"
						class="crumb"
						aria-current={i === path.length - 1 ? 'location' : undefined}
						onclick={() => void pane.go(c.to)}
					>
						{c.label}
					</button>
				{/each}
			</nav>
			<div class="views" role="group" aria-label={t('files_screen.view')}>
				{#each [['list', 'files_screen.view_list'], ['grid', 'files_screen.view_grid']] as const as [v, name] (v)}
					<button
						type="button"
						class="view"
						aria-label={t(name)}
						title={t(name)}
						aria-pressed={pane.view === v}
						onclick={() => onview?.(v)}
					>
						<Icon name={v} size="sm" />
					</button>
				{/each}
			</div>
		</div>
	</div>

	<div class="columns" role="presentation">
		{#each COLUMNS as c (c.key)}
			<button
				type="button"
				class="col {c.key}"
				aria-label={t('files_screen.sort_by', { column: t(c.label) })}
				aria-pressed={pane.sortKey === c.key}
				onclick={() => pane.sortBy(c.key)}
			>
				{t(c.label)}
				{#if pane.sortKey === c.key}<span aria-hidden="true">
						{pane.sortDir === 1 ? '▲' : '▼'}
					</span>{/if}
			</button>
		{/each}
	</div>

	<div
		bind:this={list}
		id="{id}-list"
		class="list"
		class:grid
		class:over
		role="listbox"
		aria-multiselectable="true"
		aria-label={t('files_screen.items')}
		aria-busy={pane.loading ? 'true' : undefined}
		tabindex={pane.cursor === null ? 0 : -1}
		onkeydown={keydown}
		ondragover={(e) => {
			if (e.dataTransfer?.types.includes('application/x-nodetalk-files')) {
				e.preventDefault();
				over = true;
			}
		}}
		ondragleave={() => (over = false)}
		ondrop={(e) => {
			e.preventDefault();
			over = false;
			ondropped();
		}}
	>
		{#if pane.error}
			<p class="note error" role="alert">{pane.error}</p>
		{:else if !pane.loading && !pane.entries.length && pane.loc?.kind === 'peer'}
			<p class="note">{t('files_screen.no_shares', { peer: pane.loc.peerName })}</p>
		{:else if !pane.loading && !pane.entries.length}
			<p class="note">{t('files_screen.empty')}</p>
		{/if}
		{#each pane.sorted as e (e.name)}
			<!-- Keys are handled by the listbox (arrows, Space, Enter). -->
			<!-- svelte-ignore a11y_click_events_have_key_events -->
			<div
				class="row"
				role="option"
				data-name={e.name}
				aria-selected={pane.selected.has(e.name)}
				tabindex={pane.cursor === e.name ? 0 : -1}
				draggable="true"
				ondragstart={(ev) => {
					if (!pane.selected.has(e.name)) pane.click(e.name);
					ev.dataTransfer?.setData('application/x-nodetalk-files', label);
					ondrag();
				}}
				onclick={(ev) => {
					pane.click(e.name, { toggle: ev.ctrlKey || ev.metaKey, range: ev.shiftKey });
					(ev.currentTarget as HTMLElement).focus();
				}}
				ondblclick={() => void openEntry(e)}
				use:seen={{ e, on: thumbs && grid }}
			>
				{#if grid}
					{@const url = src(e)}
					<span class="preview">
						{#if url}
							<img src={url} alt="" draggable="false" />
						{:else}
							<Icon name={icon(e)} size="lg" />
						{/if}
					</span>
					<span class="text tile-name" dir="auto">{e.name}</span>
				{:else}
					<span class="name">
						<Icon name={icon(e)} size="sm" />
						<span class="text" dir="auto">{e.name}</span>
					</span>
					<span class="size">{e.kind === 'file' ? formatBytes(e.size, locale) : ''}</span>
					<span class="mtime">
						{e.mtime
							? formatDate(e.mtime, locale, {
									dateStyle: 'short',
									timeStyle: 'short'
								})
							: ''}
					</span>
				{/if}
			</div>
		{/each}
	</div>
</section>

<style>
	.pane {
		display: flex;
		flex-direction: column;
		min-inline-size: 0;
		min-block-size: 0;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--surface-1);
	}
	.pane.active {
		border-color: var(--accent);
	}
	.head {
		display: grid;
		gap: var(--space-1);
		padding: var(--space-2);
		border-block-end: 1px solid var(--border);
	}
	select {
		inline-size: 100%;
		padding: var(--space-1) var(--space-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-1);
		color: inherit;
		font: inherit;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.views {
		display: flex;
		gap: 2px;
		margin-inline-start: auto;
	}
	.view {
		display: grid;
		place-items: center;
		padding: var(--space-1);
		border: none;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
	}
	.view[aria-pressed='true'] {
		background: var(--surface-2);
		color: inherit;
	}
	.view:focus-visible {
		outline: 2px solid var(--accent);
	}
	.list.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(7.5rem, 1fr));
		align-content: start;
		gap: var(--space-2);
		padding: var(--space-2);
	}
	.list.grid .note {
		grid-column: 1 / -1;
	}
	.list.grid .row {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--space-1);
		padding: var(--space-1);
		border-radius: var(--radius-sm);
	}
	.preview {
		display: grid;
		place-items: center;
		inline-size: 100%;
		aspect-ratio: 4 / 3;
		overflow: hidden;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		color: var(--text-muted);
	}
	.preview img {
		inline-size: 100%;
		block-size: 100%;
		object-fit: cover;
	}
	.tile-name {
		max-inline-size: 100%;
		font-size: var(--text-sm);
		text-align: center;
	}
	.crumbs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1);
		min-inline-size: 0;
	}
	.crumb {
		padding: 0 var(--space-1);
		border: none;
		border-radius: var(--radius-sm);
		background: transparent;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	.crumb[aria-current] {
		font-weight: 600;
	}
	.sep {
		color: var(--text-muted);
	}
	.columns,
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 6rem 9rem;
		gap: var(--space-2);
		align-items: center;
		padding-inline: var(--space-2);
	}
	.columns {
		padding-block: var(--space-1);
		border-block-end: 1px solid var(--border);
	}
	.col {
		padding: 0;
		border: none;
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-sm);
		text-align: start;
		cursor: pointer;
	}
	.col.size,
	.size {
		text-align: end;
	}
	.list {
		flex: 1;
		min-block-size: 0;
		overflow: auto;
		outline-offset: -2px;
	}
	.list.over {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
	}
	.row {
		padding-block: var(--space-1);
		cursor: default;
		user-select: none;
	}
	.row:hover {
		background: var(--surface-2);
	}
	.row[aria-selected='true'] {
		background: color-mix(in srgb, var(--accent) 18%, transparent);
	}
	.row:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.name {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-inline-size: 0;
	}
	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.size,
	.mtime {
		color: var(--text-muted);
		font-size: var(--text-sm);
		white-space: nowrap;
	}
	.note {
		margin: var(--space-3);
		color: var(--text-muted);
	}
	.note.error {
		color: var(--danger);
	}
</style>
