<script lang="ts">
	// Android permissions (T-1102): notifications (Android 13+) and the
	// battery optimization exemption that keeps NodeTalk reachable in the
	// background. Used by the first-run wizard and by Settings.
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.ts';
	import type { DeviceStatus } from '#lib/ipc/bindings.ts';
	import { Button, toasts } from '#lib/ui/index.ts';
	import type { SettingsApi } from './api.ts';

	let {
		api
	}: {
		api: Pick<SettingsApi, 'deviceStatus' | 'requestNotifications' | 'requestBatteryExemption'>;
	} = $props();

	let status = $state<DeviceStatus | null>(null);

	const refresh = () =>
		api
			.deviceStatus()
			.then((s) => (status = s))
			.catch(() => {});

	onMount(() => {
		void refresh();
		// The battery dialog is a system screen: re-check on return.
		const onVisible = () => {
			if (document.visibilityState === 'visible') void refresh();
		};
		document.addEventListener('visibilitychange', onVisible);
		window.addEventListener('focus', onVisible);
		return () => {
			document.removeEventListener('visibilitychange', onVisible);
			window.removeEventListener('focus', onVisible);
		};
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	async function allowNotifications(): Promise<void> {
		try {
			const state = await api.requestNotifications();
			if (state === 'denied') toasts.push({ message: t('device.notifications_denied') });
		} catch (e) {
			fail(e);
		}
		await refresh();
	}

	async function allowBackground(): Promise<void> {
		try {
			await api.requestBatteryExemption();
		} catch (e) {
			fail(e);
		}
		await refresh();
	}
</script>

{#if status}
	<ul class="perms">
		<li>
			<div class="text">
				<strong>{t('device.notifications')}</strong>
				<span>{t('device.notifications_hint')}</span>
			</div>
			{#if status.notifications === 'granted'}
				<span class="ok">{t('device.allowed')}</span>
			{:else}
				<Button size="sm" variant="primary" onclick={() => void allowNotifications()}>
					{t('device.allow')}
				</Button>
			{/if}
		</li>
		<li>
			<div class="text">
				<strong>{t('device.background')}</strong>
				<span>{t('device.background_hint')}</span>
			</div>
			{#if status.battery_exempt}
				<span class="ok">{t('device.allowed')}</span>
			{:else}
				<Button size="sm" variant="primary" onclick={() => void allowBackground()}>
					{t('device.allow')}
				</Button>
			{/if}
		</li>
	</ul>
{/if}

<style>
	.perms {
		display: grid;
		gap: var(--space-3);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-3);
	}
	.text {
		display: grid;
		flex: 1;
		gap: var(--space-1);
	}
	.text span {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.ok {
		color: var(--success);
		font-size: var(--text-sm);
	}
</style>
