<script lang="ts">
	import { ICONS, type IconName } from './registry.ts';

	type Size = 'sm' | 'md' | 'lg';

	interface Props {
		name: IconName;
		size?: Size;
		/** Accessible label; omit for decorative icons. */
		label?: string;
		class?: string;
	}

	let { name, size = 'md', label, class: className = '' }: Props = $props();
	const Component = $derived(ICONS[name]);
</script>

<Component
	class="icon {className}"
	style="inline-size: var(--icon-{size}); block-size: var(--icon-{size});"
	role={label ? 'img' : undefined}
	aria-label={label}
	aria-hidden={label ? undefined : 'true'}
	focusable="false"
/>

<style>
	:global(.icon) {
		flex: none;
		color: currentColor;
		vertical-align: middle;
	}
</style>
