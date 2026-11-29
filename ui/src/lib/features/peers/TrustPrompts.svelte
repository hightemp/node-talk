<script lang="ts">
	// Trust prompts (T-809, FR-I3/FR-I5): non-modal cards for peers that wait
	// for a decision. A changed key gets its own, louder variant.
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { Trust } from '#lib/ipc/backend.ts';
	import type { PeersStore } from '#lib/stores/index.svelte.ts';
	import { Button, IconButton, toasts } from '#lib/ui/index.ts';
	import { peerAddress, safetyRows, shownName as name } from './peers.ts';

	interface Props {
		peers: PeersStore;
		onopenchat?: (id: string) => void;
		/** Phones: part of the page under the titlebar, so it never covers
		 *  the chat header or the composer. */
		docked?: boolean;
	}

	let { peers, onopenchat, docked = false }: Props = $props();

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	function decide(id: string, trust: Trust): void {
		void peers.setTrust(id, trust).catch(fail);
	}

	function open(id: string): void {
		onopenchat?.(id);
	}
</script>

{#if peers.trustRequests.length}
	<section class="prompts" class:docked aria-label={t('trust.region')}>
		{#each peers.trustRequests as { peer, reason } (peer.id)}
			{@const title =
				reason === 'key_changed'
					? t('trust.key_changed_title', { name: name(peer) })
					: reason === 'upgraded'
						? t('trust.upgraded_title', { name: name(peer) })
						: t('trust.new_title', { name: name(peer) })}
			{@const address = peerAddress(peer)}
			<article
				class="card"
				class:warning={reason === 'key_changed'}
				data-reason={reason}
				aria-label={title}
			>
				<header>
					<Icon name={reason === 'key_changed' ? 'key-changed' : 'trusted'} />
					<h2>{title}</h2>
					{#if onopenchat}
						<IconButton
							icon="chats"
							size="sm"
							label={t('trust.open_chat')}
							onclick={() => open(peer.id)}
						/>
					{/if}
				</header>
				<p class="hint" role={reason === 'key_changed' ? 'alert' : undefined}>
					{reason === 'key_changed'
						? t('trust.key_changed_hint')
						: reason === 'upgraded'
							? t('trust.upgraded_hint')
							: t('trust.new_hint')}
				</p>
				<dl>
					{#if peer.nickname !== name(peer)}
						<dt>{t('trust.nickname')}</dt>
						<dd dir="auto">{peer.nickname}</dd>
					{/if}
					{#if address}
						<dt>{t('trust.address')}</dt>
						<dd class="mono">{address}</dd>
					{/if}
					{#await peers.safetyCode(peer.id) then code}
						{#if code}
							<dt>{t('trust.safety_code')}</dt>
							<dd class="mono code">
								{#each safetyRows(code) as row, i (i)}<span>{row}</span>{/each}
							</dd>
						{:else}
							<dt>{t('trust.fingerprint')}</dt>
							<dd class="mono code">{peer.fingerprint}</dd>
						{/if}
					{/await}
				</dl>
				<div class="actions">
					<Button variant="danger" size="sm" onclick={() => decide(peer.id, 'blocked')}>
						{t('trust.block')}
					</Button>
					<span class="spacer"></span>
					<Button variant="ghost" size="sm" onclick={() => peers.dismissTrust(peer.id)}>
						{t('trust.reject')}
					</Button>
					<Button variant="primary" size="sm" onclick={() => decide(peer.id, 'trusted')}>
						{reason === 'new' ? t('trust.accept') : t('trust.accept_new_key')}
					</Button>
				</div>
			</article>
		{/each}
	</section>
{/if}

<style>
	.prompts {
		position: fixed;
		inset-block-start: calc(var(--titlebar-h) + var(--space-3));
		inset-inline-end: var(--space-3);
		z-index: var(--z-popover);
		display: grid;
		gap: var(--space-2);
		inline-size: min(360px, calc(100vw - 2 * var(--space-3)));
		max-block-size: calc(100vh - var(--titlebar-h) - 2 * var(--space-3));
		overflow-y: auto;
	}
	.prompts.docked {
		position: static;
		inline-size: auto;
		max-block-size: 50vh;
		padding: var(--space-2);
		border-block-end: 1px solid var(--border);
	}
	.docked .card {
		box-shadow: none;
	}
	.card {
		display: grid;
		gap: var(--space-2);
		padding: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-lg);
		background: var(--surface-1);
		box-shadow: 0 8px 24px var(--shadow);
		animation: rise var(--dur-normal) var(--ease-out);
	}
	.card.warning {
		border-color: var(--warning);
		border-inline-start-width: 4px;
	}
	header {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		color: var(--accent);
	}
	.warning header {
		color: var(--warning);
	}
	h2 {
		flex: 1;
		margin: 0;
		color: var(--text);
		font-size: var(--text-md);
		overflow-wrap: anywhere;
	}
	.hint {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.warning .hint {
		color: var(--text);
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: var(--space-1) var(--space-3);
		margin: 0;
		font-size: var(--text-sm);
	}
	dt {
		color: var(--text-muted);
	}
	dd {
		margin: 0;
		min-inline-size: 0;
		overflow-wrap: anywhere;
		user-select: text;
	}
	.mono {
		font-family: var(--font-mono);
	}
	.code {
		display: grid;
		letter-spacing: 0.02em;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
	}
	.spacer {
		flex: 1;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(-8px);
		}
	}
</style>
