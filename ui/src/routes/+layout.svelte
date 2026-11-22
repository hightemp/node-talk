<script lang="ts">
	import { onMount } from 'svelte';
	import { signalReady } from '#lib/shell/ready.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	onMount(() => {
		// Not requestAnimationFrame: WebKitGTK does not run rAF callbacks for
		// a hidden window, and the window stays hidden until this call.
		setTimeout(() => void signalReady(), 0);
	});
</script>

{@render children()}
