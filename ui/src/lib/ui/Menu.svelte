<script lang="ts">
	import type { Snippet } from 'svelte';
	import { DropdownMenu } from 'bits-ui';
	import MenuItems from './MenuItems.svelte';
	import type { MenuEntry } from './menu.ts';
	import './menu.css';

	interface Props {
		items: MenuEntry[];
		/** Accessible name of the menu. */
		label: string;
		/** Render the trigger and spread `props` onto it. */
		trigger: Snippet<[Record<string, unknown>]>;
		open?: boolean;
		align?: 'start' | 'center' | 'end';
	}

	let { items, label, trigger, open = $bindable(false), align = 'end' }: Props = $props();
</script>

<DropdownMenu.Root bind:open>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			{@render trigger(props)}
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Portal>
		<DropdownMenu.Content class="floating" aria-label={label} sideOffset={4} {align}>
			<MenuItems {items} Item={DropdownMenu.Item} Separator={DropdownMenu.Separator} />
		</DropdownMenu.Content>
	</DropdownMenu.Portal>
</DropdownMenu.Root>
