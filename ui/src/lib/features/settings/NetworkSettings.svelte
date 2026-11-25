<script lang="ts">
	// Network fields (T-812): checked as you type, saved when a field is
	// left with a valid value. They apply after a restart.
	import { untrack } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import { Button, Input } from '#lib/ui/index.ts';
	import type { SettingKey, SettingsStore } from './store.svelte.ts';
	import {
		NETWORK_FIELDS,
		NETWORK_RULES,
		networkConflicts,
		validateNetwork,
		type NetworkField
	} from './validate.ts';
	import type { MessageKey } from '#lib/i18n/index.ts';

	interface Props {
		store: SettingsStore;
		/** Row filter from the settings search. */
		show: (id: string) => boolean;
	}

	let { store, show }: Props = $props();

	const LABELS = {
		discovery_port: 'settings.discovery_port',
		multicast_port: 'settings.multicast_port',
		multicast_group: 'settings.multicast_group',
		tcp_port: 'settings.tcp_port',
		peer_timeout: 'settings.peer_timeout'
	} as const satisfies Record<NetworkField, MessageKey>;

	const key = (f: NetworkField) => NETWORK_RULES[f].key as SettingKey;
	const read = () =>
		Object.fromEntries(NETWORK_FIELDS.map((f) => [f, store.get(key(f))])) as Record<
			NetworkField,
			string
		>;

	let drafts = $state(untrack(read));
	let failed = $state<Partial<Record<NetworkField, string>>>({});

	const clashes = $derived(networkConflicts(drafts));
	const errorOf = (f: NetworkField): string | undefined => {
		const own = validateNetwork(f, drafts[f]);
		if (own) return t(own);
		if (clashes.includes(f)) return t('settings.err_port_clash');
		return failed[f];
	};
	const isDefault = $derived(
		NETWORK_FIELDS.every((f) => drafts[f].trim() === NETWORK_RULES[f].fallback)
	);

	async function commit(f: NetworkField): Promise<void> {
		const value = drafts[f].trim();
		if (validateNetwork(f, value) || clashes.includes(f)) return;
		if (value === store.get(key(f))) return;
		failed = { ...failed, [f]: undefined };
		try {
			await store.save(key(f), value);
			drafts[f] = value;
		} catch (e) {
			failed = { ...failed, [f]: String((e as Error)?.message ?? e) };
		}
	}

	async function restoreDefaults(): Promise<void> {
		for (const f of NETWORK_FIELDS) drafts[f] = NETWORK_RULES[f].fallback;
		for (const f of NETWORK_FIELDS) await commit(f);
	}
</script>

<p class="hint">{t('settings.restart_hint')}</p>
<div class="grid">
	{#each NETWORK_FIELDS as f (f)}
		{#if show(f)}
			<div class="field" data-row={f}>
				<Input
					label={t(LABELS[f])}
					bind:value={drafts[f]}
					inputmode={f === 'multicast_group' ? 'decimal' : 'numeric'}
					autocomplete="off"
					spellcheck="false"
					error={errorOf(f)}
					onblur={() => void commit(f)}
					onkeydown={(e: KeyboardEvent) => {
						if (e.key === 'Enter') void commit(f);
					}}
				/>
			</div>
		{/if}
	{/each}
</div>
<div class="actions">
	<Button size="sm" variant="ghost" disabled={isDefault} onclick={() => void restoreDefaults()}>
		{t('settings.network_defaults')}
	</Button>
</div>

<style>
	.hint {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
		gap: var(--space-3) var(--space-4);
	}
	.actions {
		display: flex;
		justify-content: flex-end;
	}
</style>
