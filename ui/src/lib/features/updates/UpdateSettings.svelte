<script lang="ts">
	// Settings → Updates (T-1210): mode, channel, check now, skipped
	// version, install from file (FR-UP4, FR-UP5, FR-UP9, FR-UP10).
	import { i18n, t } from '#lib/i18n/index.ts';
	import { Button, RadioGroup, toasts } from '#lib/ui/index.ts';
	import type { UpdatesStore } from './store.svelte.ts';
	import type { UpdateChannel, UpdateMode } from './updates.ts';

	interface Props {
		updates: UpdatesStore;
		/** Which rows the settings search shows. */
		show: (row: string) => boolean;
		pickPackage?: () => Promise<string | null>;
	}

	let { updates, show, pickPackage }: Props = $props();
	const status = $derived(updates.status);
	let result = $state<string | null>(null);

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	const lastCheck = $derived(
		status?.last_check
			? new Date(status.last_check * 1000).toLocaleString(i18n.locale)
			: t('updates.never')
	);

	async function checkNow(): Promise<void> {
		result = null;
		try {
			const offer = await updates.check();
			if (offer) updates.dialogOpen = true;
			else result = t('updates.up_to_date');
		} catch (e) {
			fail(e);
		}
	}

	async function fromFile(): Promise<void> {
		const path = await pickPackage?.();
		if (!path) return;
		try {
			const r = await updates.installFile(path);
			if (r.blocked === 'transfers_active') result = t('updates.transfers_active');
			else if (r.blocked === 'needs_permission') result = t('updates.needs_permission');
			else if (r.started) result = t('updates.installing');
		} catch (e) {
			fail(e);
		}
	}
</script>

{#if status && !status.available}
	<p class="row hint" data-row="update_mode">{t('updates.unavailable')}</p>
{:else if status}
	{#if show('update_mode')}
		<div class="row" data-row="update_mode">
			<RadioGroup
				label={t('updates.mode')}
				value={status.mode}
				options={[
					{ value: 'notify', label: t('updates.mode_notify') },
					{ value: 'auto', label: t('updates.mode_auto') },
					{ value: 'off', label: t('updates.mode_off') }
				]}
				onchange={(v) => void updates.setMode(v as UpdateMode).catch(fail)}
			/>
		</div>
	{/if}
	{#if show('update_channel')}
		<div class="row" data-row="update_channel">
			<RadioGroup
				label={t('updates.channel')}
				value={status.channel}
				orientation="horizontal"
				options={[
					{ value: 'stable', label: t('updates.channel_stable') },
					{ value: 'beta', label: t('updates.channel_beta') }
				]}
				onchange={(v) => void updates.setChannel(v as UpdateChannel).catch(fail)}
			/>
			<p class="hint">{t('updates.channel_hint')}</p>
		</div>
	{/if}
	{#if show('update_check')}
		<div class="row" data-row="update_check">
			<p class="hint">
				{t('updates.current', { version: status.current })} · {t('updates.last_check', {
					when: lastCheck
				})}
			</p>
			<div class="buttons">
				<Button icon="refresh" loading={updates.checking} onclick={() => void checkNow()}>
					{t('updates.check_now')}
				</Button>
				{#if updates.offer}
					<Button
						variant="primary"
						icon="download"
						onclick={() => (updates.dialogOpen = true)}
					>
						{t('updates.show', { version: updates.offer.version })}
					</Button>
				{/if}
				{#if pickPackage && updates.info?.kind !== 'link'}
					<Button variant="ghost" icon="folder-open" onclick={() => void fromFile()}>
						{t('updates.from_file')}
					</Button>
				{/if}
			</div>
			{#if result}<p class="hint" role="status">{result}</p>{/if}
			{#if updates.info?.kind === 'link'}
				<p class="hint">{t('updates.link_only')}</p>
			{/if}
			{#if status.skipped}
				<p class="hint">
					{t('updates.skipped', { version: status.skipped })}
					<Button
						variant="ghost"
						size="sm"
						onclick={() => void updates.clearSkipped().catch(fail)}
					>
						{t('updates.unskip')}
					</Button>
				</p>
			{/if}
		</div>
	{/if}
{/if}

<style>
	.hint {
		margin: var(--space-1) 0 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-block-start: var(--space-2);
	}
</style>
