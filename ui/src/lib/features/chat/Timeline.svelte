<script lang="ts">
	// Chat timeline (T-802): reverse virtual list, day separators, author
	// groups, history paging, read receipts by visibility (FR-C14), jump to
	// latest, message menu (FR-C13).
	import { onMount, untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Message, PeerView } from '#lib/ipc/backend.ts';
	import type { ChatStore, TransfersStore } from '#lib/stores/index.svelte.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import {
		Badge,
		Dialog,
		Spinner,
		VirtualList,
		toasts,
		type MenuEntry,
		type VirtualListApi
	} from '#lib/ui/index.ts';
	import type { VisibleState } from '#lib/ui/virtual.ts';
	import { clearHits, paintHits } from '#lib/features/search/highlight.ts';
	import MessageBubble from './MessageBubble.svelte';
	import { FILE_ACTION_UI, type RunFileAction } from '#lib/features/transfers/actions.ts';
	import { fileActions, type FileAction } from '#lib/features/transfers/progress.ts';
	import {
		buildRows,
		statusInfo,
		unreadVisible,
		type MessageStyle,
		type Row
	} from './timeline.ts';

	interface Props {
		peer: PeerView;
		chats: ChatStore;
		messageStyle?: MessageStyle;
		myName?: string;
		onreply?: (message: Message) => void;
		/** File cards (T-805); file messages show as text without it. */
		transfers?: TransfersStore;
		onfile?: RunFileAction;
		/** Scroll to this message and mark it (search hit, T-811). */
		focus?: { id: string } | null;
		/** Search terms to highlight. */
		highlight?: string[];
	}

	let {
		peer,
		chats,
		messageStyle = 'bubbles',
		myName = '',
		onreply,
		transfers,
		onfile,
		focus = null,
		highlight = []
	}: Props = $props();

	/** File actions that also appear in the message menu. */
	const MENU_FILE_ACTIONS: FileAction[] = ['open', 'reveal', 'save_as'];

	type DisplayRow = Row | { kind: 'start'; key: string };

	let now = $state(Math.floor(Date.now() / 1000));
	let list = $state<VirtualListApi>();
	let visible = $state<VisibleState>({ start: 0, end: 0, atBottom: true });
	let newBelow = $state(0);
	let info = $state<Message | null>(null);
	let root = $state<HTMLElement>();
	let loading = false;
	// Bookkeeping of in-flight receipts, not UI state.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const reading = new Set<string>();

	const messages = $derived(chats.messages(peer.id));
	const peerName = $derived(peer.display_name || peer.nickname);
	const rows = $derived<DisplayRow[]>([
		{ kind: 'start', key: 'start' },
		...buildRows(messages, now, i18n.locale)
	]);

	onMount(() => {
		void chats.open(peer.id);
		void transfers?.loadPeer(peer.id).catch(() => {});
		const timer = setInterval(() => (now = Math.floor(Date.now() / 1000)), 60_000);
		const onFocus = () => markVisibleRead();
		window.addEventListener('focus', onFocus);
		document.addEventListener('visibilitychange', onFocus);
		return () => {
			clearInterval(timer);
			window.removeEventListener('focus', onFocus);
			document.removeEventListener('visibilitychange', onFocus);
		};
	});

	// Jump to the focused message once it is loaded (the caller reveals it).
	$effect(() => {
		const f = focus;
		if (!f || !list) return;
		const index = rows.findIndex((r) => r.kind === 'msg' && r.message.id === f.id);
		if (index === -1) return;
		untrack(() => list?.scrollToIndex(index, 'center'));
	});

	// Repaint hits whenever the rendered window or the terms change.
	$effect(() => {
		const terms = highlight;
		const current = focus?.id ?? null;
		void rows;
		void visible;
		if (!root) return;
		const el = root;
		const frame = requestAnimationFrame(() => paintHits(el, terms, current));
		return () => cancelAnimationFrame(frame);
	});
	onMount(() => clearHits);

	// Count incoming messages that arrive while the reader is scrolled up.
	let seen = 0;
	$effect(() => {
		const list = messages;
		untrack(() => {
			const last = list.at(-1);
			if (seen && list.length > seen && last?.direction === 'incoming' && !visible.atBottom)
				newBelow += list.length - seen;
			seen = list.length;
		});
	});

	function markVisibleRead(): void {
		if (!document.hasFocus() || document.visibilityState === 'hidden') return;
		const msgRows = rows.filter((r): r is Row => r.kind !== 'start');
		// Display rows are offset by the "start" row.
		const ids = unreadVisible(msgRows, Math.max(0, visible.start - 1), visible.end - 1);
		for (const id of ids) {
			if (reading.has(id)) continue;
			reading.add(id);
			void chats.markRead(peer.id, id).catch(() => reading.delete(id));
		}
	}

	function onvisible(state: VisibleState): void {
		visible = state;
		if (state.atBottom) newBelow = 0;
		markVisibleRead();
	}

	async function loadOlder(): Promise<void> {
		if (loading || !chats.hasMore(peer.id)) return;
		loading = true;
		try {
			await chats.loadOlder(peer.id);
		} finally {
			loading = false;
		}
	}

	function jumpToLatest(): void {
		newBelow = 0;
		list?.scrollToBottom();
	}

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	function menuFor(m: Message): MenuEntry[] {
		const items: MenuEntry[] = [];
		if (onreply && m.deleted_at === null)
			items.push({
				id: 'reply',
				label: t('chat.reply'),
				icon: 'reply',
				onSelect: () => onreply(m)
			});
		const file = m.kind === 'file' ? transfers?.byMessage(m.id) : undefined;
		if (file && m.deleted_at === null) {
			for (const a of fileActions(file).filter((x) => MENU_FILE_ACTIONS.includes(x)))
				items.push({
					id: a,
					label: t(FILE_ACTION_UI[a].label),
					icon: FILE_ACTION_UI[a].icon,
					onSelect: () => void onfile?.(file, a)
				});
			items.push({
				id: 'copy-name',
				label: t('files.copy_name'),
				icon: 'copy',
				onSelect: () => void copyText(file.file_name)
			});
		} else if (m.deleted_at === null)
			items.push({
				id: 'copy',
				label: t('chat.copy_text'),
				icon: 'copy',
				onSelect: () => void copyText(m.body)
			});
		if (m.status === 'queued' && m.direction === 'outgoing')
			items.push({
				id: 'cancel',
				label: t('chat.cancel_sending'),
				icon: 'close',
				danger: true,
				onSelect: () => void chats.cancel(peer.id, m.id).catch(fail)
			});
		items.push({ separator: true });
		items.push({ id: 'info', label: t('chat.info'), icon: 'info', onSelect: () => (info = m) });
		return items;
	}

	const fullDate = (ts: number) =>
		new Intl.DateTimeFormat(i18n.locale, { dateStyle: 'full', timeStyle: 'medium' }).format(
			new Date(ts * 1000)
		);
</script>

<div class="timeline" bind:this={root}>
	<VirtualList
		bind:this={list}
		items={rows}
		key={(r: DisplayRow) => r.key}
		estimate={52}
		stickToBottom
		threshold={400}
		label={t('chat.timeline', { name: peerName })}
		onreachstart={() => void loadOlder()}
		{onvisible}
	>
		{#snippet row(r: DisplayRow)}
			{#if r.kind === 'start'}
				<div class="start">
					{#if chats.hasMore(peer.id)}
						<Spinner decorative />
					{:else if messages.length === 0}
						<div class="empty">
							<span class="empty-icon"><Icon name="chats" size="lg" /></span>
							<h3>{t('chat.empty_title')}</h3>
							<p>
								{peer.trust === 'trusted'
									? t('chat.empty_trusted', { name: peerName })
									: t('chat.empty_untrusted', { name: peerName })}
							</p>
						</div>
					{:else}
						<p>{t('chat.beginning', { name: peerName })}</p>
					{/if}
				</div>
			{:else if r.kind === 'day'}
				<div class="day" role="separator"><span>{r.label}</span></div>
			{:else}
				{@const file =
					r.message.kind === 'file' ? transfers?.byMessage(r.message.id) : undefined}
				<MessageBubble
					message={r.message}
					first={r.first}
					last={r.last}
					style={messageStyle}
					author={r.message.direction === 'outgoing' ? myName || t('chat.you') : peerName}
					menu={menuFor(r.message)}
					transfer={file}
					rate={file ? (transfers?.rate(file.id) ?? null) : null}
					{onfile}
					focused={focus?.id === r.message.id}
				/>
			{/if}
		{/snippet}
	</VirtualList>
	{#if !visible.atBottom}
		<button
			type="button"
			class="jump"
			onclick={jumpToLatest}
			aria-label={newBelow
				? t('chat.jump_latest_new', { count: newBelow })
				: t('chat.jump_latest')}
		>
			<Icon name="jump-latest" />
			{#if newBelow}<Badge>{newBelow}</Badge>{/if}
		</button>
	{/if}
</div>

<Dialog open={info !== null} title={t('chat.info')} onclose={() => (info = null)}>
	{#if info}
		<dl class="info">
			<dt>{t('chat.info_time')}</dt>
			<dd>{fullDate(info.ts)}</dd>
			{#if info.direction === 'outgoing'}
				<dt>{t('chat.info_status')}</dt>
				<dd>{statusInfo(info.status).label}</dd>
			{/if}
			{#if info.edited_at}
				<dt>{t('chat.edited')}</dt>
				<dd>{fullDate(info.edited_at)}</dd>
			{/if}
			<dt>{t('chat.info_id')}</dt>
			<dd class="mono">{info.id}</dd>
		</dl>
	{/if}
</Dialog>

<style>
	.timeline {
		position: relative;
		display: flex;
		flex: 1;
		flex-direction: column;
		min-block-size: 0;
	}
	.start {
		display: grid;
		place-items: center;
		padding: var(--space-6) var(--space-4) var(--space-2);
		color: var(--text-muted);
		font-size: var(--text-sm);
		text-align: center;
	}
	.start p {
		margin: 0;
	}
	.empty {
		display: grid;
		justify-items: center;
		gap: var(--space-2);
		max-inline-size: 360px;
		padding-block: var(--space-8);
	}
	.empty-icon {
		display: grid;
		place-items: center;
		inline-size: 56px;
		block-size: 56px;
		border-radius: var(--radius-full);
		background: var(--surface-2);
	}
	.empty h3 {
		margin: 0;
		color: var(--text);
		font-size: var(--text-md);
	}
	.day {
		display: flex;
		justify-content: center;
		padding-block: var(--space-3) var(--space-1);
		user-select: none;
	}
	.day span {
		padding: 2px var(--space-3);
		border-radius: var(--radius-full);
		background: var(--surface-2);
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
	.jump {
		position: absolute;
		inset-block-end: var(--space-4);
		inset-inline-end: var(--space-4);
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		padding: var(--space-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-full);
		background: var(--surface-1);
		color: var(--text);
		box-shadow: 0 4px 16px var(--shadow);
		cursor: pointer;
	}
	.info {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: var(--space-2) var(--space-4);
		margin: 0;
	}
	.info dt {
		color: var(--text-muted);
	}
	.info dd {
		margin: 0;
		user-select: text;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}
</style>
