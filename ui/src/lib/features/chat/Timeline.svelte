<script lang="ts">
	// Chat timeline (T-802): reverse virtual list, day separators, author
	// groups, history paging, read receipts by visibility (FR-C14), jump to
	// latest, message menu (FR-C13).
	import { onMount, untrack } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { formatDate } from '#lib/i18n/format.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Message, PeerView, Transfer } from '#lib/ipc/backend.ts';
	import type { ChatStore, TransfersStore } from '#lib/stores/index.svelte.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import {
		Badge,
		Button,
		Dialog,
		IconButton,
		Spinner,
		VirtualList,
		toasts,
		type MenuEntry,
		type VirtualListApi
	} from '#lib/ui/index.ts';
	import type { VisibleState } from '#lib/ui/virtual.ts';
	import { clearHits, paintHits } from '#lib/features/search/highlight.ts';
	import { firstLink, plainText, transcript } from './copy.ts';
	import { idRange, selectedParts } from './selection.ts';
	import { changeState, isOwnText } from './changes.ts';
	import { QUICK_REACTIONS, chips, reactState } from './reactions.ts';
	import { QUICK_EMOJI } from './emoji.ts';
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
		/** Scroll to a message, loading history if needed (reply quotes). */
		onjump?: (msgId: string) => void;
		/** Start editing your own message in the composer (T-906). */
		onedit?: (message: Message) => void;
		/** Show Markdown messages formatted (setting `chat.markdown`, T-908). */
		markdown?: boolean;
		/** Open a picture in the image viewer (T-909). */
		onview?: (transfer: Transfer) => void;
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
		highlight = [],
		onjump,
		onedit,
		markdown = true,
		onview
	}: Props = $props();
	const loadThumb = (id: string) => transfers?.thumb(id) ?? Promise.resolve(null);

	/** Markdown messages shown as raw text by the user. */
	let raw = $state<string[]>([]);
	const formatted = (m: Message) =>
		markdown && m.format === 'markdown' && m.kind === 'text' && !raw.includes(m.id);
	const toggleRaw = (m: Message) =>
		(raw = raw.includes(m.id) ? raw.filter((x) => x !== m.id) : [...raw, m.id]);

	/** File actions that also appear in the message menu. */
	const MENU_FILE_ACTIONS: FileAction[] = ['open', 'reveal', 'save_as'];

	type DisplayRow = Row | { kind: 'start'; key: string };

	let now = $state(Math.floor(Date.now() / 1000));
	let list = $state<VirtualListApi>();
	let visible = $state<VisibleState>({ start: 0, end: 0, atBottom: true });
	let newBelow = $state(0);
	let info = $state<Message | null>(null);
	/** Message whose reaction picker is open (T-907). */
	let reacting = $state<Message | null>(null);
	/** Text shown for selecting by finger (T-1106): touch has no drag-select in bubbles. */
	let selectingText = $state<Message | null>(null);
	const touchOnly =
		typeof matchMedia === 'function' &&
		matchMedia('(hover: none) and (pointer: coarse)').matches;
	const pickerEmoji = [
		...QUICK_REACTIONS,
		...QUICK_EMOJI.filter((e) => !QUICK_REACTIONS.includes(e))
	];

	function react(m: Message, emoji: string, add: boolean): void {
		void chats.react(m.id, emoji, add).catch(fail);
	}
	/** You already reacted to `m` with `emoji` (picking it again removes it). */
	const mine = (m: Message | null, emoji: string) =>
		!!m?.reactions.some((r) => r.author === 'self' && r.emoji === emoji);
	function pickReaction(emoji: string): void {
		const m = reacting;
		reacting = null;
		if (m) react(m, emoji, !mine(m, emoji));
	}
	const nameOf = (author: string) =>
		author === 'self' ? myName || t('chat.you') : author === peer.id ? peerName : author;

	/** Message whose delete dialog is open (T-906). */
	let deleting = $state<Message | null>(null);
	const deleteAll = $derived(deleting ? changeState(deleting, peer, 'delete') : null);

	function remove(everyone: boolean): void {
		const m = deleting;
		deleting = null;
		if (m) void chats.delete(m.id, everyone).catch(fail);
	}
	let root = $state<HTMLElement>();

	// ------------------------------------------------ copying (T-816)
	/** Multi-select mode and the picked message ids. */
	let selecting = $state(false);
	let picked = $state<string[]>([]);
	let anchor: string | null = null;
	/** Selected text per message while a DOM selection is in the timeline. */
	let selection = $state<Map<string, string>>(new Map());
	/** Link under the last right-click, for "Copy link". */
	let ctxLink = $state<{ msg: string; href: string } | null>(null);
	/** The timeline was the last thing clicked (scopes Ctrl/Cmd+A). */
	let active = false;

	const authorOf = (m: Message) =>
		m.direction === 'outgoing' ? myName || t('chat.you') : peerName;

	/** The quoted message as shown in a reply (T-905). */
	function quoteOf(m: Message): { author: string; text: string | null } | null {
		if (!m.reply_to) return null;
		const original = messages.find((x) => x.id === m.reply_to);
		if (!original) return { author: '', text: null };
		if (original.deleted_at !== null)
			return { author: authorOf(original), text: t('chat.deleted') };
		return { author: authorOf(original), text: plainText(original) };
	}

	function readSelection(): void {
		const sel = window.getSelection();
		if (!root || !sel || sel.isCollapsed || sel.rangeCount === 0) {
			if (selection.size) selection = new Map<string, string>();
			return;
		}
		const range = sel.getRangeAt(0);
		selection = root.contains(range.commonAncestorContainer)
			? selectedParts(range, root)
			: new Map<string, string>();
	}

	/** Text for the clipboard from a DOM selection, or null to let it be. */
	function selectionText(): string | null {
		readSelection();
		if (selection.size === 0) return null;
		if (selection.size === 1) return [...selection.values()][0];
		const chosen = messages.filter((m) => selection.has(m.id));
		return transcript(chosen, authorOf, selection);
	}

	function oncopy(e: ClipboardEvent): void {
		if (selecting) return;
		const text = selectionText();
		if (text === null || !e.clipboardData) return;
		e.clipboardData.setData('text/plain', text);
		e.preventDefault();
	}

	function startSelecting(id: string): void {
		window.getSelection()?.removeAllRanges();
		selecting = true;
		picked = [id];
		anchor = id;
	}
	function stopSelecting(): void {
		selecting = false;
		picked = [];
		anchor = null;
	}
	function pick(m: Message, e: MouseEvent): void {
		if (m.deleted_at !== null) return;
		if (!selecting) return startSelecting(m.id);
		if (e.shiftKey && anchor) {
			const span = idRange(pickable, anchor, m.id);
			picked = [...new Set([...picked, ...span])];
		} else {
			picked = picked.includes(m.id) ? picked.filter((x) => x !== m.id) : [...picked, m.id];
			anchor = m.id;
		}
		if (!picked.length) stopSelecting();
	}
	function selectAll(): void {
		window.getSelection()?.removeAllRanges();
		selecting = true;
		picked = [...pickable];
	}
	function copyPicked(): void {
		const chosen = messages.filter((m) => picked.includes(m.id));
		if (chosen.length) void copyText(transcript(chosen, authorOf));
	}

	const editable = (t: EventTarget | null) =>
		t instanceof HTMLElement &&
		(t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));

	function onWindowKey(e: KeyboardEvent): void {
		const mod = e.ctrlKey || e.metaKey;
		if (editable(e.target)) return;
		if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'a' && active) {
			e.preventDefault();
			selectAll();
		} else if (selecting && mod && e.key.toLowerCase() === 'c') {
			e.preventDefault();
			copyPicked();
		} else if (selecting && e.key === 'Escape') {
			e.preventDefault();
			stopSelecting();
		}
	}
	function onWindowPointer(e: PointerEvent): void {
		active = !!root && e.target instanceof Node && root.contains(e.target);
	}
	function onContextCapture(e: MouseEvent): void {
		const a = (e.target as Element | null)?.closest?.('a[href]');
		const msg = (e.target as Element | null)?.closest?.<HTMLElement>('[data-msg-id]');
		ctxLink =
			a && msg ? { msg: msg.dataset.msgId ?? '', href: a.getAttribute('href') ?? '' } : null;
		readSelection();
	}
	let loading = false;
	let again = false;
	// Bookkeeping of in-flight receipts, not UI state.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	const reading = new Set<string>();

	const messages = $derived(chats.messages(peer.id));
	const pickable = $derived(messages.filter((m) => m.deleted_at === null).map((m) => m.id));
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
		if (!chats.hasMore(peer.id)) return;
		// A fast scroll can reach the top again before this load returns;
		// the list will not ask twice, so remember it and go on (T-1302).
		if (loading) {
			again = true;
			return;
		}
		loading = true;
		try {
			do {
				again = false;
				await chats.loadOlder(peer.id);
			} while (again && chats.hasMore(peer.id));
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
			if (file.local_path)
				items.push({
					id: 'copy-path',
					label: t('chat.copy_path'),
					icon: 'copy',
					onSelect: () => void copyText(file.local_path)
				});
		} else if (m.deleted_at === null) {
			const part = selection.get(m.id);
			if (part)
				items.push({
					id: 'copy-selection',
					label: t('chat.copy_selection'),
					icon: 'copy',
					onSelect: () => void copyText(selectionText() ?? part)
				});
			items.push({
				id: 'copy',
				label: t('chat.copy_text'),
				icon: 'copy',
				onSelect: () => void copyText(plainText(m))
			});
			items.push({
				id: 'copy-markdown',
				label: t('chat.copy_markdown'),
				icon: 'copy',
				onSelect: () => void copyText(m.body)
			});
			const link = ctxLink?.msg === m.id ? ctxLink.href : firstLink(m.body);
			if (link)
				items.push({
					id: 'copy-link',
					label: t('chat.copy_link'),
					icon: 'external-link',
					onSelect: () => void copyText(link)
				});
		}
		if (touchOnly && m.deleted_at === null && m.kind === 'text')
			items.push({
				id: 'select-text',
				label: t('chat.select_text'),
				icon: 'edit',
				onSelect: () => (selectingText = m)
			});
		if (m.deleted_at === null)
			items.push({
				id: 'select',
				label: t('chat.select'),
				icon: 'success',
				onSelect: () =>
					selecting ? pick(m, new MouseEvent('click')) : startSelecting(m.id)
			});
		if (markdown && m.format === 'markdown' && m.deleted_at === null && m.kind === 'text')
			items.push({
				id: 'raw',
				label: formatted(m) ? t('chat.show_raw') : t('chat.show_formatted'),
				icon: 'tune',
				onSelect: () => toggleRaw(m)
			});
		const reactNow = reactState(m, peer);
		if (reactNow)
			items.push({
				id: 'react',
				label: t('chat.react'),
				icon: 'emoji',
				disabled: !reactNow.ok,
				hint: reactNow.ok ? undefined : reactNow.reason,
				onSelect: () => (reacting = m)
			});
		const edit = changeState(m, peer, 'edit');
		if (edit && onedit)
			items.push({
				id: 'edit',
				label: t('chat.edit'),
				icon: 'edit',
				disabled: !edit.ok,
				hint: edit.ok ? undefined : edit.reason,
				onSelect: () => onedit(m)
			});
		// Any message, tombstones included, can be removed from this device.
		items.push({
			id: 'delete',
			label: t('chat.delete'),
			icon: 'delete',
			danger: true,
			onSelect: () => (deleting = m)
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
		formatDate(ts, i18n.locale, { dateStyle: 'full', timeStyle: 'medium' });
</script>

<svelte:window onkeydown={onWindowKey} onpointerdown={onWindowPointer} />
<svelte:document onselectionchange={readSelection} />

<div
	class="timeline"
	class:selecting
	bind:this={root}
	{oncopy}
	oncontextmenucapture={onContextCapture}
>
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
					{selecting}
					selected={picked.includes(r.message.id)}
					onpick={(e: MouseEvent) => pick(r.message, e)}
					quote={quoteOf(r.message)}
					reactions={chips(r.message.reactions)}
					markdown={formatted(r.message)}
					{loadThumb}
					{onview}
					{nameOf}
					onreact={reactState(r.message, peer)?.ok
						? (emoji: string, add: boolean) => react(r.message, emoji, add)
						: undefined}
					onquote={() => r.message.reply_to && onjump?.(r.message.reply_to)}
					onswipe={onreply && r.message.deleted_at === null
						? () => onreply(r.message)
						: undefined}
				/>
			{/if}
		{/snippet}
	</VirtualList>
	{#if selecting}
		<div class="select-bar" role="toolbar" aria-label={t('chat.selection_bar')}>
			<span aria-live="polite">{t('chat.selected', { count: picked.length })}</span>
			<span class="spacer"></span>
			<Button size="sm" variant="ghost" onclick={selectAll}>{t('chat.select_all')}</Button>
			<Button size="sm" variant="primary" icon="copy" onclick={copyPicked}>
				{t('chat.copy_transcript')}
			</Button>
			<IconButton
				icon="close"
				size="sm"
				label={t('chat.cancel_select')}
				onclick={stopSelecting}
			/>
		</div>
	{/if}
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

<Dialog
	open={selectingText !== null}
	title={t('chat.select_text')}
	onclose={() => (selectingText = null)}
>
	{#if selectingText}
		<p class="select-text selectable" dir="auto">{plainText(selectingText)}</p>
	{/if}
</Dialog>

<Dialog open={reacting !== null} title={t('chat.react_title')} onclose={() => (reacting = null)}>
	<div class="picker" role="group" aria-label={t('chat.react_title')}>
		{#each pickerEmoji as e (e)}
			<button
				type="button"
				class="pick"
				class:quick={QUICK_REACTIONS.includes(e)}
				aria-label={t(
					mine(reacting, e) ? 'chat.reaction_toggle_off' : 'chat.reaction_toggle_on',
					{
						emoji: e
					}
				)}
				aria-pressed={mine(reacting, e)}
				onclick={() => pickReaction(e)}
			>
				{e}
			</button>
		{/each}
	</div>
</Dialog>

<Dialog open={deleting !== null} title={t('chat.delete_title')} onclose={() => (deleting = null)}>
	{#if deleting}
		<p class="dialog-hint">
			{deleting && isOwnText(deleting)
				? t('chat.delete_hint_mine', { name: peerName })
				: t('chat.delete_hint_theirs', { name: peerName })}
		</p>
		{#if deleteAll && !deleteAll.ok}<p class="dialog-hint">{deleteAll.reason}</p>{/if}
	{/if}
	{#snippet footer()}
		<Button onclick={() => remove(false)}>{t('chat.delete_for_me')}</Button>
		{#if deleteAll}
			<Button variant="danger" disabled={!deleteAll.ok} onclick={() => remove(true)}>
				{t('chat.delete_for_everyone')}
			</Button>
		{/if}
	{/snippet}
</Dialog>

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
	.select-bar {
		position: absolute;
		inset-block-start: var(--space-2);
		inset-inline: var(--space-4);
		z-index: 1;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-lg);
		background: var(--surface-1);
		box-shadow: 0 4px 16px var(--shadow);
		font-size: var(--text-sm);
	}
	.spacer {
		flex: 1;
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
	.picker {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(40px, 1fr));
		gap: var(--space-1);
	}
	.pick {
		padding: var(--space-1);
		border: none;
		border-radius: var(--radius-md);
		background: transparent;
		font-size: 1.4rem;
		cursor: pointer;
	}
	.pick:hover,
	.pick:focus-visible {
		background: var(--surface-2);
	}
	.pick.quick {
		background: var(--surface-2);
	}
	.dialog-hint {
		margin: 0 0 var(--space-2);
		color: var(--text-muted);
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
	.select-text {
		max-block-size: 60vh;
		margin: 0;
		overflow-y: auto;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		-webkit-touch-callout: default;
	}
</style>
