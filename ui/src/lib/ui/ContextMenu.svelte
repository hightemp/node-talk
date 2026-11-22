<script lang="ts">
	import type { Snippet } from 'svelte';
	import { ContextMenu } from 'bits-ui';
	import MenuItems from './MenuItems.svelte';
	import type { MenuEntry } from './menu.ts';
	import './menu.css';

	interface Props {
		items: MenuEntry[];
		children: Snippet;
		disabled?: boolean;
	}

	let { items, children, disabled = false }: Props = $props();
</script>

<ContextMenu.Root>
	<ContextMenu.Trigger {disabled} class="context-trigger">
		{@render children()}
	</ContextMenu.Trigger>
	<ContextMenu.Portal>
		<ContextMenu.Content class="floating">
			<MenuItems {items} Item={ContextMenu.Item} Separator={ContextMenu.Separator} />
		</ContextMenu.Content>
	</ContextMenu.Portal>
</ContextMenu.Root>

<style>
	:global(.context-trigger) {
		display: contents;
	}
</style>
