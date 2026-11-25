<script lang="ts">
	// Peer card (T-815, PRD §5.5 right panel): who the peer is, the safety
	// code to compare, connection details, shared files and actions.
	import { onMount } from 'svelte';
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { PeerView, Transfer } from '#lib/ipc/backend.ts';
	import type { Stores } from '#lib/stores/index.svelte.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import { Avatar, Button, IconButton, Switch, Tabs } from '#lib/ui/index.ts';
	import { FILE_ACTION_UI, type RunFileAction } from '#lib/features/transfers/actions.ts';
	import { fileActions, formatBytes, iconFor } from '#lib/features/transfers/progress.ts';
	import { peerDetails, sharedFiles, type PanelTab } from './panel.ts';
	import { safetyRows, shownName, type PeerActions } from './peers.ts';

	interface Props {
		peer: PeerView;
		stores: Stores;
		actions: PeerActions;
		tab?: PanelTab;
		onclose: () => void;
		onfile?: RunFileAction;
		/** Scrolls the chat to a file's message. */
		onshowmessage?: (msgId: string) => void;
		now?: number;
	}

	let {
		peer,
		stores,
		actions,
		tab = $bindable('info'),
		onclose,
		onfile,
		onshowmessage,
		now = Math.floor(Date.now() / 1000)
	}: Props = $props();

	const name = $derived(shownName(peer));
	const details = $derived(peerDetails(peer, now, i18n.locale));
	const shared = $derived(sharedFiles(stores.transfers.ofPeer(peer.id), peer.id));
	const TRUST_LABELS = {
		trusted: 'panel.trust_trusted',
		unknown: 'panel.trust_unknown',
		blocked: 'panel.trust_blocked'
	} as const;
	const TRUST_ICONS = { trusted: 'trusted', unknown: 'key-changed', blocked: 'block' } as const;

	let code = $state<string | null>(null);
	let root = $state<HTMLElement>();
	onMount(() => {
		// Opened on purpose: move focus in, so Escape and Tab work at once.
		root?.querySelector<HTMLElement>('[data-panel-close-host] button')?.focus();
		void stores.peers
			.safetyCode(peer.id)
			.then((c) => (code = c))
			.catch(() => {});
		void stores.transfers.loadPeer(peer.id).catch(() => {});
	});

	const tabs = $derived([
		{ value: 'info', label: t('panel.tab_info') },
		{ value: 'files', label: t('panel.tab_files') }
	]);
	const onTab = (v: string) => (tab = v as PanelTab);
	const setPinned = (on: boolean) => actions.setPinned(peer, on);
	const setMuted = (on: boolean) => actions.setMuted(peer, on);
	const setDowngrade = (on: boolean) =>
		void stores.peers.setAllowDowngrade(peer.id, on).catch(() => {});
	const run = (x: Transfer, a: Parameters<RunFileAction>[1]) => void onfile?.(x, a);

	function onkeydown(e: KeyboardEvent): void {
		if (e.key === 'Escape') {
			e.stopPropagation();
			onclose();
		}
	}
</script>

{#snippet fileRow(x: Transfer)}
	<li>
		<Icon name={iconFor(x.file_name, x.mime ?? null)} />
		<span class="file">
			<span class="fname" title={x.file_name}>{x.file_name}</span>
			<span class="fmeta">
				{formatBytes(x.file_size, i18n.locale)} · {x.direction === 'outgoing'
					? t('transfers.to', { name })
					: t('transfers.from', { name })}
			</span>
		</span>
		{#each fileActions(x).filter((a) => a === 'open' || a === 'reveal') as a (a)}
			<IconButton
				icon={FILE_ACTION_UI[a].icon}
				size="sm"
				label={`${t(FILE_ACTION_UI[a].label)}: ${x.file_name}`}
				onclick={() => run(x, a)}
			/>
		{/each}
		{#if x.message_id && onshowmessage}
			{@const msg = x.message_id}
			<IconButton
				icon="chats"
				size="sm"
				label={`${t('panel.show_in_chat')}: ${x.file_name}`}
				onclick={() => onshowmessage(msg)}
			/>
		{/if}
	</li>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="panel" aria-label={t('panel.title')} {onkeydown} bind:this={root}>
	<header>
		<span class="spacer"></span>
		<span data-panel-close-host>
			<IconButton icon="close" size="sm" label={t('panel.close')} onclick={onclose} />
		</span>
	</header>
	<div class="who">
		<Avatar id={peer.id} {name} online={peer.online} size="lg" />
		<h2 dir="auto">{name}</h2>
		{#if peer.display_name && peer.display_name !== peer.nickname}
			<p class="nick" dir="auto">{peer.nickname}</p>
		{/if}
		<p class="trust {peer.trust}">
			<Icon name={TRUST_ICONS[peer.trust]} size="sm" />
			{t(TRUST_LABELS[peer.trust])}
		</p>
	</div>

	<Tabs label={t('panel.title')} {tabs} value={tab} onchange={onTab}>
		{#snippet panel(value)}
			{#if value === 'info'}
				<div class="section">
					<h3>{code ? t('panel.safety_code') : t('panel.fingerprint')}</h3>
					<div class="code-row">
						<code class="code">
							{#if code}
								{#each safetyRows(code) as r, i (i)}<span>{r}</span>{/each}
							{:else}
								{peer.fingerprint}
							{/if}
						</code>
						<IconButton
							icon="copy"
							size="sm"
							label={t('settings.copy')}
							onclick={() => void copyText(code ?? peer.fingerprint)}
						/>
					</div>
					<p class="hint">{t('panel.safety_hint', { name })}</p>
				</div>
				<dl class="section details">
					{#each details as d (d.label)}
						<dt>{t(d.label)}</dt>
						<dd>{d.value}</dd>
					{/each}
				</dl>
				<div class="section toggles">
					<Switch label={t('peers.pin')} checked={peer.pinned} onchange={setPinned} />
					<Switch label={t('peers.mute')} checked={peer.muted} onchange={setMuted} />
					{#if peer.pubkey}
						<Switch
							label={t('panel.allow_downgrade')}
							description={t('panel.allow_downgrade_hint')}
							checked={peer.allow_downgrade}
							onchange={setDowngrade}
						/>
					{/if}
				</div>
				<div class="section actions">
					<Button size="sm" icon="edit" onclick={() => actions.rename(peer)}>
						{t('peers.rename')}
					</Button>
					{#if peer.trust === 'unknown'}
						<Button
							size="sm"
							variant="primary"
							icon="trusted"
							onclick={() => actions.setTrust(peer, 'trusted')}
						>
							{t('peers.trust')}
						</Button>
					{:else if peer.trust === 'trusted'}
						<Button size="sm" onclick={() => actions.setTrust(peer, 'unknown')}>
							{t('peers.revoke_trust')}
						</Button>
					{/if}
					{#if peer.trust === 'blocked'}
						<Button
							size="sm"
							icon="block"
							onclick={() => actions.setTrust(peer, 'unknown')}
						>
							{t('peers.unblock')}
						</Button>
					{:else}
						<Button
							size="sm"
							variant="danger"
							icon="block"
							onclick={() => actions.setTrust(peer, 'blocked')}
						>
							{t('peers.block')}
						</Button>
					{/if}
					<Button
						size="sm"
						variant="ghost"
						icon="delete"
						onclick={() => actions.remove(peer)}
					>
						{t('panel.remove')}
					</Button>
				</div>
			{:else if !shared.images.length && !shared.files.length}
				<p class="hint empty">{t('panel.no_files', { name })}</p>
			{:else}
				{#if shared.images.length}
					<h3>{t('panel.images')}</h3>
					<ul class="files">
						{#each shared.images as x (x.id)}{@render fileRow(x)}{/each}
					</ul>
				{/if}
				{#if shared.files.length}
					<h3>{t('panel.files')}</h3>
					<ul class="files">
						{#each shared.files as x (x.id)}{@render fileRow(x)}{/each}
					</ul>
				{/if}
			{/if}
		{/snippet}
	</Tabs>
</aside>

<style>
	.panel {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		padding: var(--space-2) var(--space-4) var(--space-4);
		overflow-y: auto;
		border-inline-start: 1px solid var(--border);
		background: var(--surface-1);
	}
	header {
		display: flex;
	}
	.spacer {
		flex: 1;
	}
	.who {
		display: grid;
		justify-items: center;
		gap: var(--space-1);
		padding-block-end: var(--space-3);
		text-align: center;
	}
	h2 {
		margin: var(--space-2) 0 0;
		font-size: var(--text-lg);
		overflow-wrap: anywhere;
	}
	.nick {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.trust {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		margin: var(--space-1) 0 0;
		padding: 2px var(--space-2);
		border-radius: var(--radius-full);
		background: var(--surface-2);
		font-size: var(--text-xs);
	}
	.trust.trusted {
		color: var(--success);
	}
	.trust.unknown {
		color: var(--warning);
	}
	.trust.blocked {
		color: var(--danger);
	}
	.section {
		display: grid;
		gap: var(--space-2);
		padding-block: var(--space-3);
		border-block-end: 1px solid var(--border);
	}
	.section:last-child {
		border-block-end: none;
	}
	h3 {
		margin: var(--space-2) 0 var(--space-1);
		color: var(--text-muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.section h3 {
		margin: 0;
	}
	.code-row {
		display: flex;
		align-items: flex-start;
		gap: var(--space-2);
	}
	.code {
		display: grid;
		flex: 1;
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
		user-select: text;
	}
	.hint {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.empty {
		padding-block: var(--space-4);
		text-align: center;
	}
	.details {
		grid-template-columns: auto 1fr;
		gap: var(--space-1) var(--space-3);
		margin: 0;
		font-size: var(--text-sm);
	}
	.details dt {
		color: var(--text-muted);
	}
	.details dd {
		margin: 0;
		overflow-wrap: anywhere;
		user-select: text;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.files {
		display: grid;
		gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.files li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-1) 0;
	}
	.files li > :global(svg) {
		flex: none;
		color: var(--text-muted);
	}
	.file {
		display: grid;
		flex: 1;
		min-inline-size: 0;
	}
	.fname {
		overflow: hidden;
		font-size: var(--text-sm);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fmeta {
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
</style>
