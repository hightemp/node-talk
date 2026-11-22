<script lang="ts">
	import { getAppInfo } from '#lib/ipc/index.ts';

	// Placeholder screen for the skeleton (T-403); replaced by AppShell (T-710).
	const info = getAppInfo().catch(() => null);
</script>

<main>
	<h1>NodeTalk</h1>
	{#await info then appInfo}
		{#if appInfo}
			<p class="version">{appInfo.version}</p>
		{/if}
	{/await}
</main>

<style>
	main {
		display: grid;
		place-content: center;
		min-height: 100vh;
		text-align: center;
	}
	.version {
		opacity: 0.6;
	}
</style>
