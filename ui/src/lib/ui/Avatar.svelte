<script lang="ts">
	import { avatarColor, initials } from './util.ts';

	interface Props {
		id: string;
		name: string;
		size?: 'sm' | 'md' | 'lg';
		/** Shows an online/offline dot when set. */
		online?: boolean;
		/** Hidden from screen readers when the name is already next to it. */
		decorative?: boolean;
	}

	let { id, name, size = 'md', online, decorative = false }: Props = $props();
</script>

<span
	class="avatar {size}"
	role={decorative ? undefined : 'img'}
	aria-label={decorative ? undefined : name}
	aria-hidden={decorative ? 'true' : undefined}
	style="--avatar-bg: {avatarColor(id)}"
>
	<span aria-hidden="true">{initials(name)}</span>
	{#if online !== undefined}
		<span class="dot" class:on={online} aria-hidden="true"></span>
	{/if}
</span>

<style>
	.avatar {
		position: relative;
		display: inline-grid;
		place-items: center;
		flex: none;
		inline-size: calc(36px * var(--scale, 1));
		block-size: calc(36px * var(--scale, 1));
		border-radius: var(--radius-full);
		background: var(--avatar-bg);
		color: #ffffff; /* every avatar color is AA with white (tested) */
		font-weight: var(--weight-bold);
		font-size: var(--text-sm);
		user-select: none;
	}
	.sm {
		inline-size: calc(28px * var(--scale, 1));
		block-size: calc(28px * var(--scale, 1));
		font-size: var(--text-xs);
	}
	.lg {
		inline-size: calc(56px * var(--scale, 1));
		block-size: calc(56px * var(--scale, 1));
		font-size: var(--text-lg);
	}
	.dot {
		position: absolute;
		inset-block-end: 0;
		inset-inline-end: 0;
		inline-size: 30%;
		block-size: 30%;
		border-radius: var(--radius-full);
		border: 2px solid var(--bg);
		background: var(--text-faint);
	}
	.dot.on {
		background: var(--success);
	}
</style>
