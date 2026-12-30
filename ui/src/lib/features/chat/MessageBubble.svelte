<script lang="ts">
	// One message (T-802): bubble or list layout, links, time, status.
	// Only the text is selectable; chrome stays out of selections (FR-C15).
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Message, Transfer } from '#lib/ipc/backend.ts';
	import FileCard from '#lib/features/transfers/FileCard.svelte';
	import type { RunFileAction } from '#lib/features/transfers/actions.ts';
	import type { FileAction } from '#lib/features/transfers/progress.ts';
	import { ContextMenu, type MenuEntry } from '#lib/ui/index.ts';
	import { formatTime, linkify, statusInfo, type MessageStyle } from './timeline.ts';
	import type { ReactionChip } from './reactions.ts';
	import { renderMarkdown } from './markdown.ts';
	import { highlightCode } from './highlight-code.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import { SWIPE_REPLY, SwipeTracker } from './swipe.ts';

	interface Props {
		message: Message;
		first: boolean;
		last: boolean;
		style: MessageStyle;
		author: string;
		menu: MenuEntry[];
		/** The transfer behind a file message (T-805). */
		transfer?: Transfer;
		rate?: number | null;
		onfile?: RunFileAction;
		/** The current search hit (T-811). */
		focused?: boolean;
		/** Multi-select mode (T-816): clicks pick messages. */
		selecting?: boolean;
		selected?: boolean;
		/** Click while selecting, or Shift+click to start selecting. */
		onpick?: (e: MouseEvent) => void;
		/** The message this one answers (T-905); `text` null = not loaded. */
		quote?: { author: string; text: string | null } | null;
		/** Jump to the quoted message. */
		onquote?: () => void;
		/** Reactions under the message (T-907). */
		reactions?: ReactionChip[];
		/** Clicking a chip toggles your reaction (when you can react). */
		onreact?: (emoji: string, add: boolean) => void;
		/** Names for reaction tooltips (`self` or a peer id). */
		nameOf?: (author: string) => string;
		/** Render the body as Markdown (T-908). */
		markdown?: boolean;
		/** Thumbnails and the image viewer for file cards (T-909). */
		loadThumb?: (id: string) => Promise<string | null>;
		onview?: (transfer: Transfer) => void;
		/** Swiping the message left with a finger answers it (T-1106). */
		onswipe?: () => void;
	}

	let {
		message,
		first,
		last,
		style,
		author,
		menu,
		transfer,
		rate = null,
		onfile,
		focused = false,
		selecting = false,
		selected = false,
		onpick,
		quote = null,
		onquote,
		reactions = [],
		onreact,
		nameOf = (a: string) => a,
		markdown = false,
		loadThumb,
		onview,
		onswipe
	}: Props = $props();

	const swipe = new SwipeTracker();
	let swiping = false;
	let offset = $state(0);

	function onpointerdown(e: PointerEvent): void {
		if (e.pointerType !== 'touch' || !onswipe || selecting) return;
		swiping = true;
		swipe.start(e.clientX, e.clientY);
	}

	function onpointermove(e: PointerEvent): void {
		if (!swiping) return;
		const next = swipe.move(e.clientX, e.clientY);
		if (next === null) {
			swiping = false;
			offset = 0;
		} else offset = next;
	}

	function onpointerup(): void {
		if (!swiping) return;
		swiping = false;
		offset = 0;
		if (swipe.end()) onswipe?.();
	}

	const html = $derived(
		markdown && message.kind === 'text'
			? renderMarkdown(message.body, { copy: t('chat.copy_code') })
			: null
	);

	/** Highlights code blocks after each render (loaded on demand). */
	function codeBlocks(node: HTMLElement, rendered: string | null) {
		if (rendered !== null) void highlightCode(node);
		return {
			update: (next: string | null) => {
				if (next !== null) void highlightCode(node);
			}
		};
	}

	/** Copy buttons of code blocks (rendered HTML, so delegated here). */
	function onBodyClick(e: MouseEvent): void {
		const button = (e.target as Element | null)?.closest('[data-copy]');
		if (!button) return;
		e.preventDefault();
		void copyText(button.parentElement?.querySelector('code')?.textContent ?? '');
	}

	function onclick(e: MouseEvent): void {
		if (!onpick || (!selecting && !e.shiftKey)) return;
		// Text selection with Shift+click inside a message is not a pick.
		if (!selecting && (window.getSelection()?.toString() ?? '') !== '') return;
		e.preventDefault();
		onpick(e);
	}

	const out = $derived(message.direction === 'outgoing');
	const time = $derived(formatTime(message.ts, i18n.locale));
	const segments = $derived(linkify(message.body));
	const status = $derived(out ? statusInfo(message.status) : null);
	const deleted = $derived(message.deleted_at !== null);
	const runFile = (tr: Transfer, a: FileAction) => void onfile?.(tr, a);
</script>

<ContextMenu items={menu}>
	<!-- Picking is a pointer shortcut; the keyboard uses the menu's "Select" and Ctrl+A. -->
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div
		class="msg {style}"
		class:out
		class:first
		class:last
		class:failed={message.status === 'failed'}
		class:focused
		class:selecting
		class:selected
		data-msg-id={message.id}
		{onclick}
		{onpointerdown}
		{onpointermove}
		{onpointerup}
		onpointercancel={onpointerup}
		style:--swipe="{offset}px"
	>
		{#if offset < 0}
			<span
				class="swipe-hint"
				style:opacity={Math.min(1, -offset / SWIPE_REPLY)}
				aria-hidden="true"
			>
				<Icon name="reply" />
			</span>
		{/if}
		{#if style === 'list' && first}
			<div class="meta">
				<span class="author">{author}</span>
				<time datetime={new Date(message.ts * 1000).toISOString()}>{time}</time>
			</div>
		{/if}
		<div class="bubble">
			{#if quote && !deleted}
				<button
					type="button"
					class="quote"
					onclick={onquote}
					disabled={selecting}
					aria-label={t('chat.quote_jump', {
						author: quote.author || t('chat.quote_unknown')
					})}
				>
					{#if quote.author}<span class="q-author">{quote.author}</span>{/if}
					<span class="q-text" dir="auto">{quote.text ?? t('chat.quote_missing')}</span>
				</button>
			{/if}
			{#if message.kind === 'file' && transfer && !deleted}
				<FileCard {transfer} {rate} onaction={runFile} {loadThumb} {onview} />
			{:else if message.kind === 'file'}<Icon name="file" size="sm" />{/if}
			{#if deleted}
				<em class="body deleted">{t('chat.deleted')}</em>
			{:else if html !== null}
				<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
				<div class="body md" dir="auto" use:codeBlocks={html} onclick={onBodyClick}>
					<!-- eslint-disable-next-line svelte/no-at-html-tags -- markdown-it with html:false and safe links, tested against XSS vectors -->
					{@html html}
				</div>
			{:else if !(message.kind === 'file' && transfer)}
				<span class="body" dir="auto">
					{#each segments as s, i (i)}{#if 'url' in s}<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- external link, opened by the shell via Rust --><a
								href={s.url}
								rel="noopener noreferrer"
							>
								{s.text}
							</a>{:else}{s.text}{/if}{/each}
				</span>
			{/if}
			<span class="foot">
				{#if message.edited_at && message.deleted_at === null}<span class="edited">
						{t('chat.edited')}
					</span>{/if}
				{#if style === 'bubbles'}<time datetime={new Date(message.ts * 1000).toISOString()}>
						{time}
					</time>{/if}
				{#if status}<Icon name={status.icon} size="sm" label={status.label} />{/if}
			</span>
		</div>
		{#if reactions.length && !deleted}
			<div class="reactions">
				{#each reactions as r (r.emoji)}
					<button
						type="button"
						class="chip"
						class:mine={r.mine}
						aria-pressed={r.mine}
						disabled={!onreact || selecting}
						title={r.authors.map(nameOf).join(', ')}
						aria-label={t('chat.reaction_label', {
							emoji: r.emoji,
							count: r.count,
							names: r.authors.map(nameOf).join(', ')
						})}
						onclick={() => onreact?.(r.emoji, !r.mine)}
					>
						<span class="emoji">{r.emoji}</span>
						{#if r.count > 1}<span class="count">{r.count}</span>{/if}
					</button>
				{/each}
			</div>
		{/if}
	</div>
</ContextMenu>

<style>
	.msg {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		padding-inline: var(--space-4);
		padding-block-start: 2px;
		user-select: none;
	}
	.bubble,
	.reactions {
		transform: translateX(var(--swipe, 0));
	}
	.swipe-hint {
		position: absolute;
		inset-block-start: 50%;
		inset-inline-end: var(--space-2);
		transform: translateY(-50%);
		color: var(--accent);
	}
	/* Touch (T-1106): horizontal drags reach the swipe handler, and a long
	   press opens the menu instead of selecting a word; "Select text" in the
	   menu shows the text to select it. */
	@media (hover: none) and (pointer: coarse) {
		.msg {
			touch-action: pan-y;
			-webkit-touch-callout: none;
		}
		.msg .body {
			user-select: none;
			-webkit-user-select: none;
		}
	}
	.msg.first {
		padding-block-start: var(--space-2);
	}
	.bubbles.out {
		align-items: flex-end;
	}
	.bubble {
		position: relative;
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 0 var(--space-2);
		max-inline-size: min(72ch, 82%);
	}
	.bubbles .bubble {
		padding: var(--space-2) var(--space-3);
		border-radius: var(--radius-lg);
		background: var(--surface-2);
		color: var(--text);
	}
	.bubbles.out .bubble {
		background: var(--accent-soft);
	}
	.bubbles:not(.first) .bubble {
		border-start-start-radius: var(--radius-sm);
	}
	.bubbles:not(.last) .bubble {
		border-end-start-radius: var(--radius-sm);
	}
	.bubbles.out:not(.first) .bubble {
		border-start-start-radius: var(--radius-lg);
		border-start-end-radius: var(--radius-sm);
	}
	.bubbles.out:not(.last) .bubble {
		border-end-start-radius: var(--radius-lg);
		border-end-end-radius: var(--radius-sm);
	}
	.body.md {
		display: grid;
		gap: var(--space-1);
		/* Newlines between rendered tags are not content (beats .body). */
		white-space: normal;
	}
	.md :global(p),
	.md :global(ul),
	.md :global(ol),
	.md :global(blockquote) {
		margin: 0;
	}
	.md :global(ul),
	.md :global(ol) {
		padding-inline-start: var(--space-5);
	}
	.md :global(blockquote) {
		padding-inline-start: var(--space-2);
		border-inline-start: 3px solid var(--border-strong);
		color: var(--text-muted);
	}
	.md :global(code) {
		padding: 0 4px;
		border-radius: var(--radius-sm);
		background: var(--surface-3);
		font-family: var(--font-mono);
		font-size: 0.92em;
	}
	.md :global(.md-code) {
		display: grid;
		gap: 2px;
	}
	.md :global(.md-code pre) {
		margin: 0;
		padding: var(--space-2) var(--space-3);
		overflow-x: auto;
		border-radius: var(--radius-md);
		background: var(--surface-3);
		white-space: pre;
	}
	.md :global(.md-code code) {
		padding: 0;
		background: none;
	}
	.md :global(.md-copy) {
		justify-self: end;
		padding: 0 var(--space-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-1);
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-xs);
		cursor: pointer;
		user-select: none;
	}
	/* Syntax colors lean towards the text color: code blocks sit on a
	   darker surface, where the raw palette colors miss 4.5:1 (T-1301). */
	.md :global(.hljs-keyword),
	.md :global(.hljs-built_in),
	.md :global(.hljs-selector-tag) {
		color: color-mix(in srgb, var(--accent) 70%, var(--text));
	}
	.md :global(.hljs-string),
	.md :global(.hljs-attr) {
		color: color-mix(in srgb, var(--success) 70%, var(--text));
	}
	.md :global(.hljs-number),
	.md :global(.hljs-literal) {
		color: color-mix(in srgb, var(--warning) 70%, var(--text));
	}
	.md :global(.hljs-comment) {
		color: var(--text-muted);
		font-style: italic;
	}
	.md :global(.hljs-title),
	.md :global(.hljs-type) {
		color: color-mix(in srgb, var(--danger) 70%, var(--text));
	}
	.reactions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1);
		margin-block-start: 2px;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		padding: 0 var(--space-2);
		border: 1px solid var(--border);
		border-radius: var(--radius-full);
		background: var(--surface-1);
		color: var(--text);
		font: inherit;
		font-size: var(--text-sm);
		line-height: 1.6;
		cursor: pointer;
	}
	.chip.mine {
		border-color: var(--accent);
		background: var(--accent-soft);
	}
	.chip:disabled {
		cursor: default;
	}
	.count {
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
	.quote {
		display: grid;
		flex-basis: 100%;
		gap: 1px;
		margin-block-end: var(--space-1);
		padding: 2px var(--space-2);
		border: none;
		border-inline-start: 3px solid var(--accent);
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--accent) 10%, transparent);
		color: var(--text);
		font: inherit;
		font-size: var(--text-sm);
		text-align: start;
		cursor: pointer;
		min-inline-size: 0;
	}
	.quote:disabled {
		cursor: inherit;
	}
	.q-author {
		color: var(--accent);
		font-weight: var(--weight-bold);
		font-size: var(--text-xs);
	}
	.q-text {
		overflow: hidden;
		color: var(--text-muted);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.selecting {
		cursor: pointer;
	}
	.selecting .body {
		user-select: none;
	}
	.selected {
		background: var(--accent-soft);
	}
	.focused .bubble {
		outline: 2px solid var(--warning);
		outline-offset: 2px;
	}
	.list .bubble {
		max-inline-size: 100%;
	}
	.body {
		flex: 1 1 auto;
		min-inline-size: 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		user-select: text;
		cursor: text;
	}
	.body a {
		color: var(--accent);
		text-decoration: underline;
		text-underline-offset: 2px;
	}
	.deleted {
		color: var(--text-muted);
		user-select: none;
	}
	.foot {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		margin-inline-start: auto;
		color: var(--text-muted);
		font-size: var(--text-xs);
		white-space: nowrap;
	}
	.failed .foot {
		color: var(--danger);
	}
	.meta {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
	}
	.author {
		font-weight: var(--weight-bold);
	}
	.list.out .author {
		color: var(--accent);
	}
	.meta time {
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
</style>
