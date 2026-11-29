<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Dialog } from 'bits-ui';
	import { t } from '#lib/i18n/index.ts';
	import IconButton from './IconButton.svelte';

	interface Props {
		open?: boolean;
		title: string;
		description?: string;
		/** `sheet` slides in from the inline end (side panels, mobile). */
		variant?: 'dialog' | 'sheet';
		children?: Snippet;
		footer?: Snippet;
		onclose?: () => void;
	}

	let {
		open = $bindable(false),
		title,
		description,
		variant = 'dialog',
		children,
		footer,
		onclose
	}: Props = $props();
	let panel = $state<HTMLElement | null>(null);
</script>

<Dialog.Root
	bind:open
	onOpenChange={(o) => {
		if (!o) onclose?.();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content
			class="dialog-panel {variant}"
			bind:ref={panel}
			onOpenAutoFocus={(e) => {
				// A form starts in its first field rather than on the close
				// button (T-1301); other dialogs keep the default.
				const field = panel?.querySelector<HTMLElement>(
					'.dialog-body :is(input:not([type=hidden]), textarea, select):not(:disabled)'
				);
				if (field) {
					e.preventDefault();
					field.focus();
				}
			}}
		>
			<!-- Not <header>: portaled to <body>, it would be a second banner. -->
			<div class="dialog-header">
				<Dialog.Title class="dialog-title">{title}</Dialog.Title>
				<Dialog.Close>
					{#snippet child({ props })}
						<IconButton
							{...props}
							icon="close"
							label={t('common.close')}
							size="sm"
							tooltip={false}
						/>
					{/snippet}
				</Dialog.Close>
			</div>
			{#if description}
				<Dialog.Description class="dialog-description">{description}</Dialog.Description>
			{/if}
			{#if children}<div class="dialog-body">{@render children()}</div>{/if}
			{#if footer}<footer>{@render footer()}</footer>{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	:global(.dialog-overlay) {
		position: fixed;
		inset: 0;
		background: var(--overlay);
		z-index: var(--z-dialog);
		animation: fade var(--dur-normal) var(--ease-out);
	}
	:global(.dialog-panel) {
		position: fixed;
		z-index: var(--z-dialog);
		display: grid;
		gap: var(--space-3);
		padding: var(--space-5);
		border: 1px solid var(--border);
		background: var(--surface-1);
		color: var(--text);
		box-shadow: 0 24px 64px var(--shadow);
		outline: none;
	}
	:global(.dialog-panel.dialog) {
		inset-block-start: 50%;
		inset-inline-start: 50%;
		translate: -50% -50%;
		inline-size: min(92vw, 480px);
		max-block-size: 86vh;
		overflow: auto;
		border-radius: var(--radius-xl);
		animation: pop var(--dur-normal) var(--ease-out);
	}
	:global(.dialog-panel.sheet) {
		inset-block: 0;
		inset-inline-end: 0;
		inline-size: min(92vw, 420px);
		align-content: start;
		overflow: auto;
		border-start-start-radius: var(--radius-xl);
		border-end-start-radius: var(--radius-xl);
		animation: slide-in var(--dur-normal) var(--ease-out);
	}
	.dialog-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
	}
	:global(.dialog-title) {
		margin: 0;
		font-size: var(--text-lg);
		font-weight: var(--weight-bold);
	}
	:global(.dialog-description) {
		margin: 0;
		color: var(--text-muted);
	}
	footer {
		display: flex;
		/* Long labels (Russian) wrap instead of overflowing the panel. */
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-block-start: var(--space-2);
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	@keyframes pop {
		from {
			opacity: 0;
			scale: 0.97;
		}
	}
	@keyframes slide-in {
		from {
			opacity: 0.4;
			translate: 24px 0;
		}
	}
</style>
