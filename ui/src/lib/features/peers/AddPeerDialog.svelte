<script lang="ts">
	// Add a peer by address (T-810, FR-D6) when discovery cannot see it.
	// The new peer then goes through the normal trust flow.
	import { t } from '#lib/i18n/index.ts';
	import type { PeerView } from '#lib/ipc/backend.ts';
	import type { PeersStore } from '#lib/stores/index.svelte.ts';
	import { ApiErrorException } from '#lib/ipc/index.ts';
	import { Button, Dialog, Input } from '#lib/ui/index.ts';
	import { parseAddress } from './address.ts';

	interface Props {
		open?: boolean;
		peers: PeersStore;
		onconnected: (peer: PeerView) => void;
	}

	let { open = $bindable(false), peers, onconnected }: Props = $props();

	const ERRORS = {
		empty: 'add_peer.error_empty',
		host: 'add_peer.error_host',
		port: 'add_peer.error_port',
		port_range: 'add_peer.error_port_range'
	} as const;

	let value = $state('');
	let error = $state('');
	let busy = $state(false);

	$effect(() => {
		if (!open) {
			value = '';
			error = '';
			busy = false;
		}
	});

	async function submit(e: SubmitEvent): Promise<void> {
		e.preventDefault();
		if (busy) return;
		const parsed = parseAddress(value);
		if (!parsed.ok) {
			error = t(ERRORS[parsed.error]);
			return;
		}
		error = '';
		busy = true;
		try {
			const peer = await peers.connectManual(parsed.address);
			open = false;
			onconnected(peer);
		} catch (err) {
			// The OS text ("os error 111") is neither translated nor useful
			// (T-1610); other kinds keep the core's words.
			error =
				err instanceof ApiErrorException && err.kind === 'network'
					? t('add_peer.unreachable', { address: parsed.address })
					: t('add_peer.failed', {
							address: parsed.address,
							error: String((err as Error)?.message ?? err)
						});
		} finally {
			busy = false;
		}
	}
</script>

<Dialog bind:open title={t('add_peer.title')} description={t('add_peer.description')}>
	<form id="add-peer" onsubmit={submit} novalidate>
		<Input
			label={t('add_peer.address')}
			placeholder="192.168.1.20:45823"
			bind:value
			{error}
			hint={error ? undefined : t('add_peer.hint')}
			autocomplete="off"
			spellcheck={false}
			inputmode="url"
			disabled={busy}
		/>
	</form>
	{#snippet footer()}
		<Button onclick={() => (open = false)}>{t('common.cancel')}</Button>
		<Button variant="primary" type="submit" form="add-peer" loading={busy}>
			{t('add_peer.connect')}
		</Button>
	{/snippet}
</Dialog>
