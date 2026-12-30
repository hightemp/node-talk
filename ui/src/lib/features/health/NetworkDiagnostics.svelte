<script lang="ts">
	// What a stuck user needs (T-814): is discovery running, and which
	// address can a peer type into "Add by IP" to reach this device.
	import { t } from '#lib/i18n/index.ts';
	import type { NetworkStatus } from '#lib/ipc/backend.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import { IconButton } from '#lib/ui/index.ts';
	import { discoveryLabel, ownAddresses } from './health.ts';

	let { status }: { status: NetworkStatus } = $props();
	const addresses = $derived(ownAddresses(status));
	// Docker, libvirt, VM adapters: rarely what a peer can reach (T-1609).
	const others = $derived(
		ownAddresses({ addresses: status.other_addresses, tcp_port: status.tcp_port })
	);
	let more = $state(false);
</script>

<dl class="diag">
	{#if status.local_network === false}
		<!-- T-1102: on mobile data only, nobody on the LAN can be reached. -->
		<dt>{t('health.network')}</dt>
		<dd class="disabled">{t('health.not_on_lan')}</dd>
	{/if}
	<dt>{t('health.discovery')}</dt>
	<dd class={status.discovery.state}>{discoveryLabel(status.discovery)}</dd>
	<dt>{t('health.your_address')}</dt>
	<dd class="addresses">
		{#if addresses.length || others.length}
			<ul>
				{#each more ? [...addresses, ...others] : addresses as a (a)}
					<li>
						<code>{a}</code>
						<IconButton
							icon="copy"
							size="sm"
							label={t('health.copy_address', { address: a })}
							onclick={() => void copyText(a)}
						/>
					</li>
				{/each}
			</ul>
			{#if others.length && !more}
				<button type="button" class="more" onclick={() => (more = true)}>
					{t('health.more_addresses', { count: others.length })}
				</button>
			{/if}
		{:else}
			{t('health.no_address')}
		{/if}
	</dd>
</dl>

<style>
	.diag {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: var(--space-1) var(--space-3);
		margin: 0;
		font-size: var(--text-sm);
		text-align: start;
	}
	dt {
		color: var(--text-muted);
	}
	.more {
		padding: 0;
		border: none;
		background: none;
		color: var(--accent);
		font: inherit;
		cursor: pointer;
	}
	dd {
		margin: 0;
		min-inline-size: 0;
		color: var(--text);
	}
	/* Under its label at full width: a machine with many interfaces lists
	   a dozen addresses, too wide beside the label in the peer list. */
	dd.addresses {
		grid-column: 1 / -1;
	}
	dd.failed {
		color: var(--danger);
	}
	dd.disabled {
		color: var(--warning);
	}
	ul {
		display: grid;
		gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}
	code {
		min-inline-size: 0;
		overflow-wrap: anywhere;
		font-family: var(--font-mono);
		user-select: text;
	}
</style>
