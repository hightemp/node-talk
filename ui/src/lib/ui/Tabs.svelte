<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Tabs } from 'bits-ui';

	interface Props {
		label: string;
		tabs: { value: string; label: string }[];
		value?: string;
		panel: Snippet<[string]>;
		onchange?: (value: string) => void;
	}

	let { label, tabs, value = $bindable(tabs[0]?.value ?? ''), panel, onchange }: Props = $props();
</script>

<Tabs.Root bind:value onValueChange={(v) => onchange?.(v)} class="tabs">
	<Tabs.List class="tab-list" aria-label={label}>
		{#each tabs as tab (tab.value)}
			<Tabs.Trigger value={tab.value} class="tab">{tab.label}</Tabs.Trigger>
		{/each}
	</Tabs.List>
	{#each tabs as tab (tab.value)}
		<Tabs.Content value={tab.value} class="tab-panel">{@render panel(tab.value)}</Tabs.Content>
	{/each}
</Tabs.Root>

<style>
	:global(.tab-list) {
		display: flex;
		gap: var(--space-1);
		border-block-end: 1px solid var(--border);
	}
	:global(.tab) {
		padding-block: var(--space-2);
		padding-inline: var(--space-3);
		border: none;
		border-block-end: 2px solid transparent;
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		cursor: pointer;
	}
	:global(.tab[data-state='active']) {
		border-block-end-color: var(--accent);
		color: var(--text);
	}
	:global(.tab-panel) {
		padding-block: var(--space-3);
		outline: none;
	}
</style>
