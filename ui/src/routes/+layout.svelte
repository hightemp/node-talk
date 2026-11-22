<script lang="ts">
	import '#lib/theme/tokens.css';
	import { onMount } from 'svelte';
	import { initTheme } from '#lib/theme/index.ts';
	import { initI18n } from '#lib/i18n/index.ts';
	import { signalReady, startShell } from '#lib/shell/index.ts';
	import InputContextMenu from '#lib/shell/InputContextMenu.svelte';
	import { Toaster } from '#lib/ui/index.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let ready = $state(false);

	onMount(() => {
		let stop: (() => void) | undefined;
		// Theme first so the first visible frame is already themed. Not
		// requestAnimationFrame: WebKitGTK does not run rAF callbacks for a
		// hidden window, and the window stays hidden until signalReady().
		void Promise.all([initTheme(), initI18n()])
			.then(([theme]) => {
				stop = startShell(theme);
				ready = true;
			})
			.finally(() => setTimeout(() => void signalReady(), 0));
		return () => stop?.();
	});
</script>

{#if ready}
	{@render children()}
	<InputContextMenu />
	<Toaster />
{/if}
