<script lang="ts">
	// In-chat search bar (T-811): core full-text search, hits newest first,
	// ↑ goes to older hits and ↓ to newer ones (Enter / Shift+Enter).
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { Message } from '#lib/ipc/backend.ts';
	import type { ChatStore } from '#lib/stores/index.svelte.ts';
	import { IconButton } from '#lib/ui/index.ts';
	import { searchTerms, stepIndex } from './search.ts';

	interface Props {
		chats: ChatStore;
		peerId: string;
		/** The current hit and the terms to highlight; `null` without one. */
		onresult: (hit: Message | null, terms: string[]) => void;
		onclose: () => void;
		/** Debounce for typing, ms. */
		delay?: number;
	}

	let { chats, peerId, onresult, onclose, delay = 200 }: Props = $props();

	let query = $state('');
	let results = $state<Message[]>([]);
	let index = $state(-1);
	let searched = $state(false);
	let input = $state<HTMLInputElement>();
	let timer: ReturnType<typeof setTimeout> | undefined;
	/** Typed since the last search. */
	let pending = false;
	let seq = 0;

	onMount(() => {
		input?.focus();
		return () => clearTimeout(timer);
	});

	function emit(): void {
		onresult(results[index] ?? null, searchTerms(query));
	}

	async function run(q: string): Promise<void> {
		clearTimeout(timer);
		pending = false;
		const mine = ++seq;
		const found = q.trim() ? await chats.search(peerId, q).catch(() => []) : [];
		if (mine !== seq) return;
		results = found;
		index = found.length ? 0 : -1;
		searched = !!q.trim();
		emit();
	}

	function oninput(): void {
		clearTimeout(timer);
		pending = true;
		timer = setTimeout(() => void run(query), delay);
	}

	function step(dir: 1 | -1): void {
		if (!results.length) return;
		index = stepIndex(index, results.length, dir);
		emit();
	}

	function onkeydown(e: KeyboardEvent): void {
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			onclose();
		} else if (e.key === 'Enter') {
			e.preventDefault();
			if (pending) void run(query);
			else step(e.shiftKey ? -1 : 1);
		}
	}

	/** Focuses the field again (Ctrl+F while already open). */
	export function focus(): void {
		input?.select();
	}
</script>

<div class="chat-search" role="search">
	<input
		bind:this={input}
		bind:value={query}
		type="search"
		aria-label={t('search.in_chat')}
		placeholder={t('search.in_chat')}
		autocomplete="off"
		spellcheck="false"
		{oninput}
		{onkeydown}
	/>
	<span class="count" aria-live="polite">
		{#if results.length}
			{t('search.position', { current: index + 1, total: results.length })}
		{:else if searched}
			{t('search.no_results')}
		{/if}
	</span>
	<IconButton
		icon="match-prev"
		size="sm"
		label={t('search.older')}
		disabled={results.length < 2}
		onclick={() => step(1)}
	/>
	<IconButton
		icon="match-next"
		size="sm"
		label={t('search.newer')}
		disabled={results.length < 2}
		onclick={() => step(-1)}
	/>
	<IconButton icon="close" size="sm" label={t('search.close')} onclick={onclose} />
</div>

<style>
	.chat-search {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		padding: var(--space-2) var(--space-3);
		border-block-end: 1px solid var(--border);
		background: var(--surface-1);
	}
	input {
		flex: 1;
		min-inline-size: 0;
		padding: var(--space-1) var(--space-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--bg);
		color: var(--text);
		font: inherit;
		font-size: var(--text-sm);
	}
	input:focus-visible {
		outline: 2px solid var(--focus-ring);
		outline-offset: 0;
	}
	.count {
		min-inline-size: 5rem;
		color: var(--text-muted);
		font-size: var(--text-sm);
		text-align: end;
		white-space: nowrap;
	}
</style>
