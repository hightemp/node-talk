<script lang="ts">
	import { DropdownMenu } from 'bits-ui';
	import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager';
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import { inputMenu } from './input-menu.svelte.ts';
	import '#lib/ui/menu.css';

	const clipboard = { readText, writeText };
	let anchor = $state<HTMLElement>();
	const editable = $derived(
		!!inputMenu.target && !inputMenu.target.readOnly && !inputMenu.target.disabled
	);
</script>

<span
	bind:this={anchor}
	class="anchor"
	style:inset-inline-start="{inputMenu.x}px"
	style:inset-block-start="{inputMenu.y}px"
></span>
<DropdownMenu.Root bind:open={inputMenu.open}>
	<DropdownMenu.Portal>
		<DropdownMenu.Content
			class="floating"
			customAnchor={anchor}
			align="start"
			aria-label={t('input.menu')}
		>
			<DropdownMenu.Item
				class="floating-item"
				disabled={!inputMenu.hasSelection || !editable}
				onSelect={() => void inputMenu.cut(clipboard)}
			>
				<span>{t('input.cut')}</span>
			</DropdownMenu.Item>
			<DropdownMenu.Item
				class="floating-item"
				disabled={!inputMenu.hasSelection}
				onSelect={() => void inputMenu.copy(clipboard)}
			>
				<Icon name="copy" size="sm" /><span>{t('input.copy')}</span>
			</DropdownMenu.Item>
			<DropdownMenu.Item
				class="floating-item"
				disabled={!editable}
				onSelect={() => void inputMenu.paste(clipboard)}
			>
				<span>{t('input.paste')}</span>
			</DropdownMenu.Item>
			<DropdownMenu.Separator class="floating-separator" />
			<DropdownMenu.Item class="floating-item" onSelect={() => inputMenu.selectAll()}>
				<span>{t('input.select_all')}</span>
			</DropdownMenu.Item>
		</DropdownMenu.Content>
	</DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
	.anchor {
		position: fixed;
		inline-size: 0;
		block-size: 0;
		pointer-events: none;
	}
</style>
