<script lang="ts">
	// Transfers screen (T-807): every active and recent transfer, filters,
	// selection with bulk actions, and "clear finished". Copies between
	// folders of this device (T-1510) have their own section on top.
	import { SvelteSet } from 'svelte/reactivity';
	import { onMount, untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { formatDate } from '#lib/i18n/format.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Transfer } from '#lib/ipc/backend.ts';
	import type { Stores } from '#lib/stores/index.svelte.ts';
	import { isTauri } from '#lib/stores/app.ts';
	import {
		Banner,
		Button,
		Checkbox,
		EmptyState,
		IconButton,
		Input,
		Progress,
		toasts
	} from '#lib/ui/index.ts';
	import {
		FILE_ACTION_UI,
		createFileActions,
		withNativePickers,
		type FilePickers
	} from './actions.ts';
	import {
		eta,
		fileActions,
		fileIcon,
		formatBytes,
		formatDuration,
		statusKey,
		type FileAction
	} from './progress.ts';
	import {
		DIR_FILTERS,
		STATE_FILTERS,
		bulkActions,
		bulkTargets,
		filterTransfers,
		isRunning,
		summarize,
		type BulkAction,
		type DirFilter,
		type StateFilter
	} from './screen.ts';

	interface Props {
		stores: Stores;
		onopenchat: (peerId: string) => void;
		pickFolder?: FilePickers['pickFolder'];
		pickSavePath?: FilePickers['pickSavePath'];
		/** Opens a settings section (downloads folder problem, T-814). */
		onsettings?: (section: string) => void;
	}

	let { stores, onopenchat, pickFolder, pickSavePath, onsettings }: Props = $props();

	const STATE_LABELS = {
		all: 'transfers.filter_all',
		active: 'transfers.filter_active',
		done: 'transfers.filter_done',
		failed: 'transfers.filter_failed'
	} as const;
	const DIR_LABELS = {
		all: 'transfers.dir_all',
		incoming: 'transfers.dir_incoming',
		outgoing: 'transfers.dir_outgoing'
	} as const;
	const BULK_LABELS = {
		pause: 'transfers.bulk_pause',
		resume: 'transfers.bulk_resume',
		cancel: 'transfers.bulk_cancel',
		clear: 'transfers.bulk_clear'
	} as const;
	/** Row buttons; accepting into a folder stays in the chat card. */
	const ROW_ACTIONS: FileAction[] = [
		'accept',
		'reject',
		'pause',
		'resume',
		'cancel',
		'open',
		'reveal',
		'save_as'
	];

	let stateFilter = $state<StateFilter>('all');
	let dir = $state<DirFilter>('all');
	let query = $state('');
	const selected = new SvelteSet<string>();

	const transfers = untrack(() => stores.transfers);
	const runFile = untrack(() =>
		createFileActions(
			transfers,
			withNativePickers({ pickFolder, pickSavePath }, isTauri()),
			(id) => stores.peers.get(id)
		)
	);

	const peerName = (id: string) => {
		const p = stores.peers.get(id);
		return p ? p.display_name || p.nickname : undefined;
	};
	const all = $derived(transfers.list);
	const jobs = $derived(transfers.localJobs);
	const JOB_STATES = {
		running: 'transfers.local_state_running',
		done: 'transfers.local_state_done',
		failed: 'transfers.local_state_failed',
		cancelled: 'transfers.local_state_cancelled'
	} as const;

	/** The folder a job copies into. */
	const dirOf = (path: string) => {
		const cut = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
		return cut > 0 ? path.slice(0, cut) : path;
	};
	const visible = $derived(filterTransfers(all, { state: stateFilter, dir, query }, peerName));
	const chosen = $derived(visible.filter((x) => selected.has(x.id)));
	const bulk = $derived(bulkActions(chosen));
	const summary = $derived(summarize(all));
	const allChosen = $derived(visible.length > 0 && chosen.length === visible.length);

	onMount(() => {
		void transfers.loadRecent().catch(() => {});
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	async function runBulk(action: BulkAction): Promise<void> {
		const targets = bulkTargets(chosen, action);
		selected.clear();
		try {
			if (action === 'clear') await transfers.clear(targets.map((x) => x.id));
			else for (const x of targets) await transfers[action](x.id);
		} catch (e) {
			fail(e);
		}
	}

	function toggleAll(on: boolean): void {
		selected.clear();
		if (on) for (const x of visible) selected.add(x.id);
	}

	function meta(x: Transfer): string[] {
		const locale = i18n.locale;
		const size = formatBytes(x.file_size, locale);
		if (!isRunning(x) || x.state === 'pending') {
			const s = statusKey(x);
			return [size, s ? t(s) : ''].filter(Boolean);
		}
		const parts = [
			t('files.progress', { done: formatBytes(x.bytes_done, locale), total: size })
		];
		const rate = transfers.rate(x.id);
		if (x.state === 'paused') parts.push(t('files.paused'));
		else if (rate) {
			parts.push(t('files.speed', { speed: formatBytes(rate, locale) }));
			const left = eta(x, rate);
			if (left !== null) parts.push(t('files.eta', { time: formatDuration(left, locale) }));
		}
		return parts;
	}

	const when = (ts: number | null) =>
		ts ? formatDate(ts, i18n.locale, { dateStyle: 'medium', timeStyle: 'short' }) : '';

	function radioKeys<T extends string>(
		e: KeyboardEvent,
		list: readonly T[],
		set: (v: T) => void,
		cur: T
	) {
		const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
		if (!step) return;
		e.preventDefault();
		const rtl = document.documentElement.dir === 'rtl' ? -1 : 1;
		const next = list[(list.indexOf(cur) + step * rtl + list.length) % list.length];
		set(next);
		(e.currentTarget as HTMLElement)
			.querySelector<HTMLElement>(`[data-value="${next}"]`)
			?.focus();
	}
</script>

<section class="screen" aria-labelledby="transfers-title">
	<header>
		<div class="title">
			<h1 id="transfers-title">{t('transfers.title')}</h1>
			{#if summary.running}
				<span class="summary">{t('transfers.running', { count: summary.running })}</span>
			{/if}
		</div>
		{#if stores.health.downloadsBlocked && stores.health.status}
			<Banner
				kind="error"
				title={t('health.downloads_title')}
				description={t('health.downloads_hint', {
					dir: stores.health.status.downloads_dir
				})}
			>
				{#snippet actions()}
					{#if onsettings}
						<Button size="sm" icon="folder-open" onclick={() => onsettings('files')}>
							{t('health.choose_folder')}
						</Button>
					{/if}
				{/snippet}
			</Banner>
		{/if}
		{#if summary.running && summary.total}
			<Progress value={summary.done / summary.total} label={t('transfers.title')} />
		{/if}
		<div class="tools">
			<Input
				type="search"
				label={t('transfers.search')}
				hideLabel
				placeholder={t('transfers.search')}
				bind:value={query}
				autocomplete="off"
			/>
			<div
				class="chips"
				role="radiogroup"
				aria-label={t('transfers.filter_state')}
				tabindex="-1"
				onkeydown={(e) =>
					radioKeys(e, STATE_FILTERS, (v) => (stateFilter = v), stateFilter)}
			>
				{#each STATE_FILTERS as f (f)}
					<button
						type="button"
						role="radio"
						data-value={f}
						aria-checked={stateFilter === f}
						tabindex={stateFilter === f ? 0 : -1}
						onclick={() => (stateFilter = f)}
					>
						{t(STATE_LABELS[f])}
					</button>
				{/each}
			</div>
			<div
				class="chips"
				role="radiogroup"
				aria-label={t('transfers.filter_dir')}
				tabindex="-1"
				onkeydown={(e) => radioKeys(e, DIR_FILTERS, (v) => (dir = v), dir)}
			>
				{#each DIR_FILTERS as f (f)}
					<button
						type="button"
						role="radio"
						data-value={f}
						aria-checked={dir === f}
						tabindex={dir === f ? 0 : -1}
						onclick={() => (dir = f)}
					>
						{t(DIR_LABELS[f])}
					</button>
				{/each}
			</div>
		</div>
		{#if visible.length}
			<div class="bar">
				<Checkbox
					label={t('transfers.select_all')}
					checked={allChosen}
					onchange={toggleAll}
				/>
				<div class="bulk" role="toolbar" aria-label={t('transfers.bulk')}>
					{#if chosen.length}
						<span class="count">
							{t('transfers.selected', { count: chosen.length })}
						</span>
						{#each bulk as a (a)}
							<Button
								size="sm"
								variant={a === 'cancel' ? 'danger' : 'secondary'}
								onclick={() => void runBulk(a)}
							>
								{t(BULK_LABELS[a])}
							</Button>
						{/each}
					{:else if summary.finished}
						<Button
							size="sm"
							variant="ghost"
							icon="delete"
							onclick={() => void transfers.clear().catch(fail)}
						>
							{t('transfers.clear_finished')}
						</Button>
					{/if}
				</div>
			</div>
		{/if}
	</header>

	{#if jobs.length}
		<section class="local" aria-labelledby="local-title">
			<h2 id="local-title">{t('transfers.local_title')}</h2>
			<ul class="list local-list">
				{#each jobs as j (j.id)}
					<li data-job={j.id} class:failed={j.state === 'failed'}>
						<span class="icon">
							<Icon name={j.files_total > 1 ? 'folder' : 'file'} size="lg" />
						</span>
						<div class="text">
							<span class="name" title={j.to} dir="auto">{j.name}</span>
							<span class="sub">
								<Icon name={j.remove_source ? 'transfers' : 'copy'} size="sm" />
								<span>
									{t(
										j.remove_source
											? 'transfers.local_move'
											: 'transfers.local_copy',
										{
											dir: dirOf(j.to)
										}
									)}
								</span>
								<span>{when(j.started_at)}</span>
							</span>
							<span class="meta">
								<span>
									{t('transfers.local_bytes', {
										done: formatBytes(j.bytes_done, i18n.locale),
										total: formatBytes(j.bytes_total, i18n.locale)
									})}
								</span>
								{#if j.files_total > 1}
									<span>
										{t('transfers.local_files', {
											done: j.files_done,
											total: j.files_total
										})}
									</span>
								{/if}
								<span>{t(JOB_STATES[j.state])}</span>
								{#if j.error}<span class="error">{j.error}</span>{/if}
							</span>
							{#if j.state === 'running'}
								<Progress
									value={j.bytes_total ? j.bytes_done / j.bytes_total : 0}
									label={t('transfers.local_progress', { name: j.name })}
								/>
							{/if}
						</div>
						<div class="actions">
							{#if j.state === 'running'}
								<IconButton
									size="sm"
									icon="close"
									label={t('transfers.local_cancel', { name: j.name })}
									tone="danger"
									onclick={() => void transfers.cancelLocal(j.id).catch(fail)}
								/>
							{/if}
						</div>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if all.length === 0 && jobs.length}
		<!-- Only copies on this device so far. -->
	{:else if all.length === 0}
		<EmptyState
			icon="transfers"
			title={t('transfers.empty_title')}
			description={t('transfers.empty_hint')}
		/>
	{:else if visible.length === 0}
		<p class="nomatch">{t('transfers.no_match')}</p>
	{:else}
		<ul class="list">
			{#each visible as x (x.id)}
				{@const name = peerName(x.peer_id) ?? x.peer_id}
				{@const out = x.direction === 'outgoing'}
				<li data-transfer={x.id} class:failed={x.state === 'failed'}>
					<Checkbox
						label={t('transfers.select', { name: x.file_name })}
						hideLabel
						checked={selected.has(x.id)}
						onchange={(on) => (on ? selected.add(x.id) : selected.delete(x.id))}
					/>
					<span class="icon"><Icon name={fileIcon(x)} size="lg" /></span>
					<div class="text">
						<span class="name" title={x.local_path} dir="auto">{x.file_name}</span>
						<span class="sub">
							<Icon name={out ? 'upload' : 'download'} size="sm" />
							<span>{t(out ? 'transfers.to' : 'transfers.from', { name })}</span>
							<span>{when(x.started_at)}</span>
						</span>
						<span class="meta">
							{#each meta(x) as part, i (i)}<span>{part}</span>{/each}
						</span>
						{#if x.state === 'active' || x.state === 'paused'}
							<Progress
								value={x.file_size ? x.bytes_done / x.file_size : 0}
								label={t('files.progress_label', { name: x.file_name })}
							/>
						{/if}
					</div>
					<div class="actions">
						{#each fileActions(x).filter((a) => ROW_ACTIONS.includes(a)) as a (a)}
							<IconButton
								size="sm"
								icon={FILE_ACTION_UI[a].icon}
								label={t(FILE_ACTION_UI[a].label)}
								tone={a === 'cancel' || a === 'reject' ? 'danger' : 'default'}
								onclick={() => void runFile(x, a)}
							/>
						{/each}
						<IconButton
							size="sm"
							icon="chats"
							label={t('transfers.open_chat', { name })}
							onclick={() => onopenchat(x.peer_id)}
						/>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<style>
	.screen {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
	header {
		display: grid;
		gap: var(--space-3);
		padding: var(--space-4) var(--space-4) var(--space-2);
		border-block-end: 1px solid var(--border);
	}
	.title {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
	}
	h1 {
		margin: 0;
		font-size: var(--text-xl);
	}
	.summary {
		color: var(--accent);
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
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		min-block-size: 32px;
	}
	.bulk {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
	}
	.count {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.local {
		display: grid;
		gap: var(--space-1);
		padding-block-start: var(--space-2);
		border-block-end: 1px solid var(--border);
	}
	.local h2 {
		margin: 0;
		padding-inline: var(--space-4);
		font-size: var(--text-sm);
		font-weight: 600;
		color: var(--text-muted);
	}
	.local-list {
		flex: none;
		max-block-size: 40vh;
	}
	.meta .error {
		color: var(--danger);
	}
	.list {
		flex: 1;
		margin: 0;
		padding: var(--space-2);
		overflow-y: auto;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-2) var(--space-3);
		border-radius: var(--radius-md);
	}
	li:hover {
		background: var(--surface-2);
	}
	.icon {
		display: inline-grid;
		flex: none;
		place-items: center;
		inline-size: 40px;
		block-size: 40px;
		border-radius: var(--radius-md);
		background: var(--surface-2);
		color: var(--accent);
	}
	.failed .icon,
	.failed .meta {
		color: var(--danger);
	}
	.text {
		display: grid;
		flex: 1;
		gap: 2px;
		min-inline-size: 0;
	}
	.name,
	.sub,
	.meta {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.name {
		font-weight: var(--weight-bold);
	}
	.sub,
	.meta {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.sub {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.meta > span + span::before {
		content: ' · ';
	}
	.actions {
		display: flex;
		flex: none;
		gap: var(--space-1);
	}
	.nomatch {
		margin: var(--space-6) var(--space-4);
		color: var(--text-muted);
		text-align: center;
	}
</style>
