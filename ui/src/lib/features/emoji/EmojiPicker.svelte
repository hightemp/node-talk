<script lang="ts">
	// Full emoji picker (T-1403, FR-C16): group tabs, search in the UI
	// language, skin tone and recently used, shared by the composer and the
	// reaction dialog. Only the open tab (or the results) is in the DOM.
	import { onMount } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { appSettingsApi } from '#lib/features/settings/api.ts';
	import Input from '#lib/ui/Input.svelte';
	import {
		RECENT_KEY,
		TAB_ICON,
		TAB_IDS,
		TAB_LABEL,
		TONE_KEY,
		TONE_LABEL,
		TONE_SWATCH,
		loadEmojiSet,
		parseRecent,
		parseTone,
		pushRecent,
		searchEmoji,
		searchLocales,
		withTone,
		type EmojiSet,
		type TabId
	} from './emoji.ts';

	interface Prefs {
		get(key: string): Promise<string | null>;
		set(key: string, value: string): Promise<void>;
	}
	interface Props {
		onpick: (emoji: string) => void;
		/** Emoji already chosen (your reactions), shown pressed. */
		selected?: (emoji: string) => boolean;
		load?: (locales: string[]) => Promise<EmojiSet>;
		prefs?: Prefs;
	}

	let { onpick, selected, load = loadEmojiSet, prefs = appSettingsApi() }: Props = $props();

	/** Grid columns; arrow keys move by this much vertically. */
	const COLS = 8;
	const id = $props.id();

	let set = $state<EmojiSet | null>(null);
	let failed = $state(false);
	let tab = $state<TabId>('smileys');
	let query = $state('');
	let recent = $state<string[]>([]);
	let tone = $state(0);
	let toneOpen = $state(false);
	let grid = $state<HTMLElement>();

	$effect(() => {
		const locales = searchLocales(
			i18n.locale,
			typeof navigator === 'undefined' ? '' : navigator.language
		);
		failed = false;
		load(locales).then(
			(s) => (set = s),
			() => (failed = true)
		);
	});

	onMount(async () => {
		try {
			const [r, tn] = await Promise.all([prefs.get(RECENT_KEY), prefs.get(TONE_KEY)]);
			recent = parseRecent(r);
			tone = parseTone(tn);
			if (recent.length && tab === 'smileys' && !query) tab = 'recent';
		} catch {
			// No settings: defaults.
		}
	});

	const searching = $derived(query.trim() !== '');
	const shown = $derived.by(() => {
		if (!set) return [];
		if (searching)
			return searchEmoji(set, query).map((e) => ({
				char: withTone(e, tone),
				label: e.label
			}));
		if (tab === 'recent')
			return recent.map((c) => ({ char: c, label: set?.byChar.get(c)?.label || c }));
		const g = set.groups.find((x) => x.id === tab);
		return (g?.items ?? []).map((e) => ({ char: withTone(e, tone), label: e.label }));
	});

	function pick(char: string): void {
		recent = pushRecent(recent, char);
		void prefs.set(RECENT_KEY, recent.join(' ')).catch(() => {});
		onpick(char);
	}

	function chooseTone(n: number): void {
		tone = n;
		toneOpen = false;
		void prefs.set(TONE_KEY, String(n)).catch(() => {});
	}

	function selectTab(next: TabId, focus = false): void {
		tab = next;
		query = '';
		if (grid) grid.scrollTop = 0;
		if (focus) document.getElementById(`${id}-tab-${next}`)?.focus();
	}

	function onTabKey(e: KeyboardEvent): void {
		const i = TAB_IDS.indexOf(tab);
		const n = TAB_IDS.length;
		const to =
			e.key === 'ArrowRight'
				? (i + 1) % n
				: e.key === 'ArrowLeft'
					? (i - 1 + n) % n
					: e.key === 'Home'
						? 0
						: e.key === 'End'
							? n - 1
							: -1;
		if (to < 0) return;
		e.preventDefault();
		selectTab(TAB_IDS[to], true);
	}

	function cells(): HTMLButtonElement[] {
		return [...(grid?.querySelectorAll<HTMLButtonElement>('button.cell') ?? [])];
	}

	function onGridKey(e: KeyboardEvent): void {
		const all = cells();
		const i = all.indexOf(document.activeElement as HTMLButtonElement);
		if (i < 0) return;
		const step: Record<string, number> = {
			ArrowRight: 1,
			ArrowLeft: -1,
			ArrowDown: COLS,
			ArrowUp: -COLS
		};
		let to = i + (step[e.key] ?? 0);
		if (e.key === 'Home') to = 0;
		else if (e.key === 'End') to = all.length - 1;
		else if (!(e.key in step)) return;
		e.preventDefault();
		all[Math.max(0, Math.min(all.length - 1, to))]?.focus();
	}

	function onSearchKey(e: KeyboardEvent): void {
		if (e.key === 'Enter' && shown[0]) {
			e.preventDefault();
			pick(shown[0].char);
		} else if (e.key === 'ArrowDown') {
			e.preventDefault();
			cells()[0]?.focus();
		}
	}
</script>

<div class="picker">
	<div class="top">
		<div class="search">
			<Input
				type="search"
				label={t('emoji.search')}
				hideLabel
				placeholder={t('emoji.search')}
				bind:value={query}
				onkeydown={onSearchKey}
			/>
		</div>
		<button
			type="button"
			class="tone"
			aria-label={t('emoji.tone')}
			title={t('emoji.tone')}
			aria-expanded={toneOpen}
			onclick={() => (toneOpen = !toneOpen)}
		>
			{TONE_SWATCH[tone]}
		</button>
	</div>
	{#if toneOpen}
		<div class="tones" role="radiogroup" aria-label={t('emoji.tone')}>
			{#each TONE_SWATCH as swatch, n (n)}
				<button
					type="button"
					role="radio"
					aria-checked={tone === n}
					aria-label={t(TONE_LABEL[n])}
					title={t(TONE_LABEL[n])}
					onclick={() => chooseTone(n)}
				>
					{swatch}
				</button>
			{/each}
		</div>
	{/if}
	<div class="tabs" role="tablist" aria-label={t('emoji.groups')}>
		{#each TAB_IDS as tid (tid)}
			<button
				type="button"
				role="tab"
				id="{id}-tab-{tid}"
				class="tab"
				aria-selected={!searching && tab === tid}
				aria-controls="{id}-panel"
				aria-label={t(TAB_LABEL[tid])}
				title={t(TAB_LABEL[tid])}
				tabindex={tab === tid ? 0 : -1}
				onclick={() => selectTab(tid)}
				onkeydown={onTabKey}
			>
				{TAB_ICON[tid]}
			</button>
		{/each}
	</div>
	<div
		bind:this={grid}
		id="{id}-panel"
		class="panel"
		role={searching ? 'group' : 'tabpanel'}
		aria-labelledby={searching ? undefined : `${id}-tab-${tab}`}
		aria-label={searching ? t('emoji.results') : undefined}
		tabindex="-1"
	>
		{#if failed}
			<p class="note">{t('emoji.load_failed')}</p>
		{:else if !set}
			<p class="note">{t('emoji.loading')}</p>
		{:else if shown.length === 0}
			<p class="note">{searching ? t('emoji.no_results') : t('emoji.recent_empty')}</p>
		{:else}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="grid" onkeydown={onGridKey}>
				{#each shown as e (e.char)}
					<button
						type="button"
						class="cell"
						aria-label={e.label}
						title={e.label}
						aria-pressed={selected ? selected(e.char) : undefined}
						onclick={() => pick(e.char)}
					>
						{e.char}
					</button>
				{/each}
			</div>
		{/if}
	</div>
</div>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		inline-size: min(21rem, calc(100vw - 2rem));
	}
	.top {
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}
	.search {
		flex: 1;
		min-inline-size: 0;
	}
	.tone,
	.tones button,
	.tab,
	.cell {
		border: none;
		border-radius: var(--radius-sm);
		background: transparent;
		cursor: pointer;
		font-family: inherit;
	}
	.tone {
		flex: none;
		inline-size: 2.25rem;
		block-size: 2.25rem;
		font-size: 1.25rem;
	}
	.tones {
		display: flex;
		justify-content: space-between;
	}
	.tones button {
		inline-size: 2.25rem;
		block-size: 2.25rem;
		font-size: 1.25rem;
	}
	.tones button[aria-checked='true'] {
		background: var(--surface-2);
		outline: 1px solid var(--accent);
	}
	.tabs {
		display: flex;
		justify-content: space-between;
		border-block-end: 1px solid var(--border);
	}
	.tab {
		padding-block: var(--space-1);
		padding-inline: 0;
		inline-size: 2rem;
		border-block-end: 2px solid transparent;
		border-radius: 0;
		font-size: 1.1rem;
		opacity: 0.6;
	}
	.tab[aria-selected='true'] {
		border-block-end-color: var(--accent);
		opacity: 1;
	}
	.panel {
		block-size: 15rem;
		overflow-y: auto;
		scrollbar-gutter: stable;
		outline: none;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(8, minmax(0, 1fr));
		gap: 2px;
	}
	.cell {
		block-size: 2.5rem;
		font-size: 1.4rem;
		line-height: 1;
	}
	.tone:hover,
	.tones button:hover,
	.tab:hover,
	.cell:hover,
	.cell:focus-visible {
		background: var(--surface-2);
		opacity: 1;
	}
	.cell[aria-pressed='true'] {
		background: var(--surface-2);
		outline: 1px solid var(--accent);
	}
	.note {
		margin: 0;
		padding: var(--space-4);
		color: var(--text-muted);
		text-align: center;
	}
</style>
