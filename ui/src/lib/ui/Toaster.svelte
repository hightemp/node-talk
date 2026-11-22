<script lang="ts">
	import { t } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import { toasts, type ToastQueue } from './toast.svelte.ts';

	let { queue = toasts }: { queue?: ToastQueue } = $props();
	const icons = { info: 'info', success: 'success', error: 'status-failed' } as const;
</script>

<div class="toaster" aria-live="polite" aria-atomic="false">
	{#each queue.items as toast (toast.id)}
		<div class="toast {toast.kind}" role={toast.kind === 'error' ? 'alert' : 'status'}>
			<Icon name={icons[toast.kind]} size="sm" />
			<span>{toast.message}</span>
			<button
				class="dismiss"
				aria-label={t('common.dismiss')}
				onclick={() => queue.dismiss(toast.id)}
			>
				<Icon name="close" size="sm" />
			</button>
		</div>
	{/each}
</div>

<style>
	.toaster {
		position: fixed;
		inset-block-end: var(--space-4);
		inset-inline: 0;
		display: grid;
		justify-items: center;
		gap: var(--space-2);
		z-index: var(--z-toast);
		pointer-events: none;
	}
	.toast {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		max-inline-size: min(90vw, 480px);
		padding-block: var(--space-2);
		padding-inline: var(--space-3);
		border: 1px solid var(--border);
		border-radius: var(--radius-lg);
		background: var(--surface-1);
		color: var(--text);
		box-shadow: 0 8px 24px var(--shadow);
		pointer-events: auto;
		animation: rise var(--dur-normal) var(--ease-out);
	}
	.success {
		color: var(--success);
	}
	.error {
		color: var(--danger);
	}
	.toast span {
		color: var(--text);
	}
	.dismiss {
		display: grid;
		place-items: center;
		padding: var(--space-1);
		border: none;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}
</style>
