<script lang="ts">
	import '#lib/theme/tokens.css';
	import { onMount } from 'svelte';
	import { initTheme } from '#lib/theme/index.ts';
	import { initI18n } from '#lib/i18n/index.ts';
	import { signalReady } from '#lib/shell/ready.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	onMount(() => {
		// Theme first so the first visible frame is already themed. Not
		// requestAnimationFrame: WebKitGTK does not run rAF callbacks for a
		// hidden window, and the window stays hidden until signalReady().
		void Promise.all([initTheme(), initI18n()]).finally(() =>
			setTimeout(() => void signalReady(), 0)
		);
	});
</script>

{@render children()}
