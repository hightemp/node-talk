<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Popover } from 'bits-ui';
	import './menu.css';

	interface Props {
		open?: boolean;
		trigger: Snippet<[Record<string, unknown>]>;
		children: Snippet;
		side?: 'top' | 'bottom' | 'left' | 'right';
		/** Focus the first field on open; off on touch so no keyboard pops up. */
		autofocus?: boolean;
	}

	let {
		open = $bindable(false),
		trigger,
		children,
		side = 'top',
		autofocus = true
	}: Props = $props();

	function onOpenAutoFocus(e: Event): void {
		if (autofocus) return;
		// Focus the surface itself: keyboard users stay inside, no field is active.
		e.preventDefault();
		(e.currentTarget as HTMLElement | null)?.focus();
	}
</script>

<Popover.Root bind:open>
	<Popover.Trigger>
		{#snippet child({ props })}
			{@render trigger(props)}
		{/snippet}
	</Popover.Trigger>
	<Popover.Portal>
		<Popover.Content
			class="floating"
			{side}
			sideOffset={6}
			collisionPadding={8}
			{onOpenAutoFocus}
		>
			{@render children()}
		</Popover.Content>
	</Popover.Portal>
</Popover.Root>
