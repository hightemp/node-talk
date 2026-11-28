<script lang="ts">
	// NodeTalk 0.1.x import (T-1002, FR-X4/FR-X5): the result of the
	// first-start copy, the data found on this device, "import again"
	// (adds only what is missing), another file, and the warning not to
	// run both versions at once. Used by the wizard and by Settings.
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import { Banner, Button, Checkbox, toasts } from '#lib/ui/index.ts';
	import {
		canAdopt,
		countsText,
		reportText,
		type ImportApi,
		type ImportReport,
		type LegacyStatus
	} from './import.ts';

	interface Props {
		api: ImportApi;
		/** This device's peer id (to tell whether the old identity differs). */
		peerId?: string;
		/** Picks another 0.1.x database file; no button without it. */
		pickFile?: () => Promise<string | null>;
		onimported?: (report: ImportReport) => void;
		/** First-run wizard: after an import only its result is shown. */
		wizard?: boolean;
	}

	let { api, peerId, pickFile, onimported, wizard = false }: Props = $props();

	let status = $state<LegacyStatus | null>(null);
	let adopt = $state(false);
	let busy = $state(false);

	const last = $derived(status?.last ?? null);
	const found = $derived(wizard && last ? null : (status?.found ?? null));
	const offerAdopt = $derived(canAdopt(found, peerId) && last?.identity !== 'adopted');

	async function refresh(): Promise<void> {
		try {
			status = await api.legacyStatus();
		} catch {
			status = { found: null, last: null };
		}
	}
	onMount(() => void refresh());

	async function run(path: string | null): Promise<void> {
		if (busy) return;
		busy = true;
		try {
			const report = await api.importLegacy(path, adopt && path === null);
			toasts.push({ message: reportText(report), kind: 'success' });
			adopt = false;
			await refresh();
			onimported?.(report);
		} catch (e) {
			toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });
		} finally {
			busy = false;
		}
	}

	async function choose(): Promise<void> {
		const path = await pickFile?.();
		if (path) await run(path);
	}
</script>

<div class="legacy" aria-busy={status === null}>
	{#if status}
		{#if last}
			<p class="result" role="status">{reportText(last)}</p>
			{#if last.identity === 'adopted'}
				<p class="hint">{t('import.restart_identity')}</p>
			{:else if last.identity === 'differs'}
				<p class="hint">{t('import.identity_kept')}</p>
			{/if}
		{/if}
		{#if found}
			<p class="found">
				{t('import.found', { nick: found.nick || '—', counts: countsText(found) })}
				<code dir="ltr">{found.path}</code>
			</p>
			{#if offerAdopt}
				<Checkbox label={t('import.adopt')} bind:checked={adopt} />
				<p class="hint">{t('import.adopt_hint')}</p>
			{/if}
		{:else if !last}
			<p class="hint">{t('import.none_found')}</p>
		{/if}
		<div class="actions">
			{#if found}
				<Button
					variant={last ? 'secondary' : 'primary'}
					loading={busy}
					onclick={() => run(null)}
				>
					{last ? t('import.again') : t('import.run')}
				</Button>
			{/if}
			{#if pickFile}
				<Button variant="ghost" disabled={busy} onclick={() => void choose()}>
					{t('import.choose')}
				</Button>
			{/if}
		</div>
		{#if found || last}
			<Banner
				kind="warning"
				title={t('import.warn_title')}
				description={t('import.warn_parallel')}
			/>
		{/if}
	{/if}
</div>

<style>
	.legacy {
		display: grid;
		gap: var(--space-3);
	}
	p {
		margin: 0;
	}
	.found {
		display: grid;
		gap: var(--space-1);
	}
	code {
		overflow-wrap: anywhere;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.hint {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.actions:empty {
		display: none;
	}
</style>
