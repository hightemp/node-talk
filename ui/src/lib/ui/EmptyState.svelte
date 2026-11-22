<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Icon, type IconName } from '#lib/icons/index.ts';

	interface Props {
		icon: IconName;
		title: string;
		description?: string;
		action?: Snippet;
	}

	let { icon, title, description, action }: Props = $props();
</script>

<div class="empty">
	<span class="icon"><Icon name={icon} size="lg" /></span>
	<h2>{title}</h2>
	{#if description}<p>{description}</p>{/if}
	{#if action}<div class="action">{@render action()}</div>{/if}
</div>

<style>
	.empty {
		display: grid;
		justify-items: center;
		gap: var(--space-2);
		padding: var(--space-8);
		text-align: center;
		color: var(--text-muted);
	}
	.icon {
		display: grid;
		place-items: center;
		inline-size: calc(56px * var(--scale, 1));
		block-size: calc(56px * var(--scale, 1));
		border-radius: var(--radius-full);
		background: var(--surface-2);
		color: var(--text-muted);
	}
	h2 {
		margin: 0;
		font-size: var(--text-lg);
		color: var(--text);
	}
	p {
		margin: 0;
		max-inline-size: 36ch;
	}
	.action {
		margin-block-start: var(--space-2);
	}
</style>
