<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Tooltip } from 'bits-ui';

	interface Props {
		text: string;
		/** Render the trigger and spread `props` onto it. */
		children: Snippet<[Record<string, unknown>]>;
		side?: 'top' | 'bottom' | 'left' | 'right';
		disabled?: boolean;
	}

	let { text, children, side = 'bottom', disabled = false }: Props = $props();
</script>

<Tooltip.Provider delayDuration={400} skipDelayDuration={200}>
	<Tooltip.Root {disabled}>
		<Tooltip.Trigger>
			{#snippet child({ props })}
				{@render children(props)}
			{/snippet}
		</Tooltip.Trigger>
		<Tooltip.Portal>
			<Tooltip.Content class="tooltip" role="tooltip" {side} sideOffset={6}>
				{text}
			</Tooltip.Content>
		</Tooltip.Portal>
	</Tooltip.Root>
</Tooltip.Provider>

<style>
	:global(.tooltip) {
		max-inline-size: 280px;
		white-space: pre-line;
		padding-block: var(--space-1);
		padding-inline: var(--space-2);
		border-radius: var(--radius-sm);
		background: var(--text);
		color: var(--bg);
		font-size: var(--text-sm);
		z-index: var(--z-tooltip);
		/* bits-ui sets pointer-events inline; a tooltip must never take a click
		   meant for what lies under it (an open menu's first item). */
		pointer-events: none !important;
		animation: tip-in var(--dur-fast) var(--ease-out);
	}
	@keyframes tip-in {
		from {
			opacity: 0;
		}
	}
</style>
