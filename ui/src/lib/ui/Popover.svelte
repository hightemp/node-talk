<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Popover } from 'bits-ui';
	import './menu.css';

	interface Props {
		open?: boolean;
		trigger: Snippet<[Record<string, unknown>]>;
		children: Snippet;
		side?: 'top' | 'bottom' | 'left' | 'right';
	}

	let { open = $bindable(false), trigger, children, side = 'top' }: Props = $props();
</script>

<Popover.Root bind:open>
	<Popover.Trigger>
		{#snippet child({ props })}
			{@render trigger(props)}
		{/snippet}
	</Popover.Trigger>
	<Popover.Portal>
		<Popover.Content class="floating" {side} sideOffset={6} collisionPadding={8}>
			{@render children()}
		</Popover.Content>
	</Popover.Portal>
</Popover.Root>
