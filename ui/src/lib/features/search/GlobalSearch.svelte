<script lang="ts">
	// Global search (T-811, Ctrl+Shift+F): messages across every chat; a
	// result opens its chat scrolled to the message.
	import { Command, Dialog } from 'bits-ui';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { formatDate } from '#lib/i18n/format.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Message } from '#lib/ipc/backend.ts';
	import type { ChatStore, PeersStore } from '#lib/stores/index.svelte.ts';
	import { Avatar } from '#lib/ui/index.ts';
	import { searchTerms, snippet } from './search.ts';

	interface Props {
		open?: boolean;
		chats: ChatStore;
		peers: PeersStore;
		onopen: (peerId: string, msgId: string) => void;
		/** Debounce for typing, ms. */
		delay?: number;
	}

	let { open = $bindable(false), chats, peers, onopen, delay = 200 }: Props = $props();

	let query = $state('');
	let results = $state<Message[]>([]);
	let searched = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let seq = 0;

	const terms = $derived(searchTerms(query));

	$effect(() => {
		const q = query;
		clearTimeout(timer);
		const mine = ++seq;
		if (!q.trim()) {
			results = [];
			searched = false;
			return;
		}
		timer = setTimeout(() => {
			void chats
				.search(null, q)
				.catch(() => [])
				.then((found) => {
					if (mine !== seq) return;
					results = found;
					searched = true;
				});
		}, delay);
		return () => clearTimeout(timer);
	});

	$effect(() => {
		if (!open) query = '';
	});

	const peerName = (id: string) => {
		const p = peers.get(id);
		return p ? p.display_name || p.nickname : id;
	};

	const when = (ts: number) =>
		formatDate(ts, i18n.locale, { dateStyle: 'medium', timeStyle: 'short' });

	function choose(m: Message): void {
		open = false;
		// Run after the dialog has closed and returned focus.
		setTimeout(() => onopen(m.peer_id, m.id), 0);
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Portal>
		<Dialog.Overlay class="gsearch-overlay" />
		<Dialog.Content class="gsearch" aria-label={t('search.all')}>
			<Dialog.Title class="gsearch-title">{t('search.all')}</Dialog.Title>
			<Command.Root shouldFilter={false} loop label={t('search.all')}>
				<div class="field">
					<Icon name="search" size="md" />
					<Command.Input
						class="gsearch-input"
						placeholder={t('search.all_placeholder')}
						bind:value={query}
						autocomplete="off"
						spellcheck={false}
					/>
				</div>
				<Command.List class="gsearch-list" aria-label={t('palette.results')}>
					<Command.Viewport>
						{#if searched && !results.length}
							<p class="empty">{t('search.no_results')}</p>
						{:else if !query.trim()}
							<p class="empty">{t('search.all_hint')}</p>
						{/if}
						{#each results as m (m.id)}
							<Command.Item
								class="gsearch-item"
								value={m.id}
								onSelect={() => choose(m)}
							>
								<Avatar id={m.peer_id} name={peerName(m.peer_id)} size="sm" />
								<span class="text">
									<span class="head">
										<span class="peer">{peerName(m.peer_id)}</span>
										{#if m.direction === 'outgoing'}
											<span class="you">{t('search.you')}</span>
										{/if}
										<time datetime={new Date(m.ts * 1000).toISOString()}>
											{when(m.ts)}
										</time>
									</span>
									<span class="snippet" dir="auto">
										{#each snippet(m.body, terms) as part, i (i)}{#if part.hit}<mark>
													{part.text}
												</mark>{:else}{part.text}{/if}{/each}
									</span>
								</span>
							</Command.Item>
						{/each}
					</Command.Viewport>
				</Command.List>
			</Command.Root>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	:global(.gsearch-overlay) {
		position: fixed;
		inset: 0;
		z-index: var(--z-dialog);
		background: var(--overlay);
	}
	:global(.gsearch) {
		position: fixed;
		z-index: var(--z-dialog);
		inset-block-start: 10vh;
		inset-inline-start: 50%;
		translate: -50% 0;
		display: flex;
		flex-direction: column;
		inline-size: min(92vw, 640px);
		max-block-size: 76vh;
		overflow: hidden;
		border: 1px solid var(--border);
		border-radius: var(--radius-xl);
		background: var(--surface-1);
		color: var(--text);
		box-shadow: 0 24px 64px var(--shadow);
		outline: none;
	}
	:global(.gsearch-title) {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	.field {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding-inline: var(--space-4);
		border-block-end: 1px solid var(--border);
		color: var(--text-muted);
	}
	:global(.gsearch-input) {
		flex: 1;
		min-inline-size: 0;
		padding-block: var(--space-3);
		border: none;
		background: transparent;
		color: var(--text);
		font: inherit;
		font-size: var(--text-md);
		outline: none;
	}
	:global(.gsearch-list) {
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: var(--space-2);
	}
	:global(.gsearch-item) {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
		padding: var(--space-2);
		border-radius: var(--radius-md);
		cursor: pointer;
	}
	:global(.gsearch-item[data-selected]) {
		background: var(--accent-soft);
	}
	.text {
		display: grid;
		flex: 1;
		gap: 2px;
		min-inline-size: 0;
	}
	.head {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		font-size: var(--text-sm);
	}
	.peer {
		overflow: hidden;
		font-weight: var(--weight-bold);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.you {
		color: var(--text-muted);
	}
	time {
		margin-inline-start: auto;
		color: var(--text-muted);
		font-size: var(--text-xs);
		white-space: nowrap;
	}
	.snippet {
		overflow: hidden;
		color: var(--text-muted);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}
	mark {
		border-radius: 2px;
		background: color-mix(in srgb, var(--warning) 35%, transparent);
		color: var(--text);
	}
	.empty {
		margin: 0;
		padding: var(--space-6) var(--space-2);
		color: var(--text-muted);
		text-align: center;
	}
</style>
