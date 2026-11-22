<script lang="ts">
	import { t } from '#lib/i18n/index.ts';

	interface Props {
		label?: string;
		size?: 'sm' | 'md';
		/** Inside controls that already expose busy state (aria-busy). */
		decorative?: boolean;
	}

	let { label, size = 'md', decorative = false }: Props = $props();
</script>

{#if decorative}
	<span class="spinner {size}" aria-hidden="true"></span>
{:else}
	<span class="spinner {size}" role="status" aria-label={label ?? t('common.loading')}></span>
{/if}

<style>
	.spinner {
		display: inline-block;
		inline-size: var(--icon-md);
		block-size: var(--icon-md);
		border: 2px solid currentColor;
		border-block-start-color: transparent;
		border-radius: var(--radius-full);
		animation: spin 0.8s linear infinite;
		opacity: 0.8;
	}
	.sm {
		inline-size: var(--icon-sm);
		block-size: var(--icon-sm);
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.spinner {
			animation-duration: 2.4s;
		}
	}
</style>
