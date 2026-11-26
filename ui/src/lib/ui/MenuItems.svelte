<script lang="ts">
	import type { Component } from 'svelte';
	import { Icon } from '#lib/icons/index.ts';
	import Kbd from './Kbd.svelte';
	import { isSeparator, type MenuEntry } from './menu.ts';

	interface Props {
		items: MenuEntry[];
		Item: Component<{
			class?: string;
			disabled?: boolean;
			onSelect?: () => void;
			children?: import('svelte').Snippet;
		}>;
		Separator: Component<{ class?: string }>;
	}

	let { items, Item, Separator }: Props = $props();
</script>

{#each items as entry, i (isSeparator(entry) ? `sep-${i}` : entry.id)}
	{#if isSeparator(entry)}
		<Separator class="floating-separator" />
	{:else}
		<Item
			class="floating-item {entry.danger ? 'danger' : ''}"
			disabled={entry.disabled}
			onSelect={entry.onSelect}
		>
			{#if entry.icon}<Icon name={entry.icon} size="sm" />{/if}
			{#if entry.hint}
				<span class="floating-text">
					<span>{entry.label}</span>
					<span class="floating-hint">{entry.hint}</span>
				</span>
			{:else}
				<span>{entry.label}</span>
			{/if}
			{#if entry.shortcut}<span class="shortcut"><Kbd shortcut={entry.shortcut} /></span>{/if}
		</Item>
	{/if}
{/each}
