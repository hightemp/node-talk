<script lang="ts">
	// First run shows the onboarding wizard (T-813), then the app.
	import { onMount } from 'svelte';
	import AppShell from '#lib/shell/AppShell.svelte';
	import Titlebar from '#lib/shell/Titlebar.svelte';
	import ResizeHandles from '#lib/shell/ResizeHandles.svelte';
	import Onboarding from '#lib/features/onboarding/Onboarding.svelte';
	import { ONBOARDED_KEY } from '#lib/features/onboarding/onboarding.ts';
	import { appSettingsApi } from '#lib/features/settings/api.ts';
	import { call, commands } from '#lib/ipc/index.ts';
	import { isTauri } from '#lib/stores/app.ts';
	import { currentTheme } from '#lib/theme/index.ts';
	import type { Platform } from '#lib/ui/index.ts';

	const api = appSettingsApi();
	let onboarded = $state<boolean | null>(null);
	/** Without system decorations the wizard needs our window controls. */
	let bar = $state<{ custom: boolean; platform: Platform } | null>(null);

	onMount(() => {
		void api
			.get(ONBOARDED_KEY)
			.then((v) => (onboarded = v === '1'))
			// Without settings, do not trap the user in the wizard.
			.catch(() => (onboarded = true));
		if (isTauri())
			void call(commands.titlebarInfo())
				.then((i) => (bar = { custom: i.custom, platform: i.platform as Platform }))
				.catch(() => {});
	});
</script>

{#if onboarded === false}
	<div class="first-run">
		{#if bar?.custom}
			<Titlebar minimal custom platform={bar.platform} />
		{/if}
		<Onboarding {api} theme={currentTheme()} oncomplete={() => (onboarded = true)} />
		{#if bar?.custom && bar.platform === 'linux'}
			<ResizeHandles />
		{/if}
	</div>
{:else if onboarded}
	<AppShell />
{/if}

<style>
	.first-run {
		display: grid;
		grid-template-rows: auto 1fr;
		block-size: 100vh;
		background: var(--bg);
	}
	.first-run > :global(:only-child) {
		grid-row: 1 / -1;
	}
</style>
