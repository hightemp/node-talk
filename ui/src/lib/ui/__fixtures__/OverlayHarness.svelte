<script lang="ts">
	import Button from '../Button.svelte';
	import Dialog from '../Dialog.svelte';
	import Menu from '../Menu.svelte';
	import ContextMenu from '../ContextMenu.svelte';
	import IconButton from '../IconButton.svelte';
	import Tabs from '../Tabs.svelte';
	import Popover from '../Popover.svelte';
	import type { MenuEntry } from '../menu.ts';

	let open = $state(false);
	let chosen = $state('');
	/** Last chosen menu item, read by the tests. */
	export function getChosen(): string {
		return chosen;
	}

	const items: MenuEntry[] = [
		{ id: 'rename', label: 'Rename', icon: 'edit', onSelect: () => (chosen = 'rename') },
		{ separator: true },
		{
			id: 'block',
			label: 'Block',
			icon: 'block',
			danger: true,
			onSelect: () => (chosen = 'block')
		}
	];
	const contextItems: MenuEntry[] = [
		{
			id: 'copy',
			label: 'Copy text',
			icon: 'copy',
			shortcut: 'Mod+C',
			onSelect: () => (chosen = 'copy')
		}
	];
</script>

<Button onclick={() => (open = true)}>Open dialog</Button>
<Dialog bind:open title="Add peer by IP" description="Enter address and port">
	<p>Body</p>
</Dialog>

<Menu {items} label="More actions">
	{#snippet trigger(props: Record<string, unknown>)}
		<button {...props}>More actions</button>
	{/snippet}
</Menu>

<ContextMenu items={contextItems}>
	<p>Right-click me</p>
</ContextMenu>

<IconButton icon="send" label="Send message" />

<Tabs
	label="Settings sections"
	value="general"
	tabs={[
		{ value: 'general', label: 'General' },
		{ value: 'network', label: 'Network' }
	]}
>
	{#snippet panel(value)}
		<p>{value === 'general' ? 'General panel' : 'Network panel'}</p>
	{/snippet}
</Tabs>

<Popover>
	{#snippet trigger(props: Record<string, unknown>)}
		<button {...props}>Reactions</button>
	{/snippet}
	<p>Pick a reaction</p>
</Popover>

<Popover autofocus={false}>
	{#snippet trigger(props: Record<string, unknown>)}
		<button {...props}>Emoji</button>
	{/snippet}
	<input aria-label="Search emoji" />
</Popover>
