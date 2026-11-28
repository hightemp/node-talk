<script lang="ts">
	// T-1005: another NodeTalk on the network uses this device's identity
	// (a copied data folder, or 0.1.x still running next to 1.0). Peers
	// would reach either copy at random, so this stays up until dismissed.
	import { t } from '#lib/i18n/index.ts';
	import type { HealthStore } from '#lib/stores/index.svelte.ts';
	import { Banner, Button } from '#lib/ui/index.ts';

	let { health }: { health: HealthStore } = $props();

	let dismissed = $state<string[]>([]);
	const shown = $derived(health.conflicts.filter((a) => !dismissed.includes(a)));
</script>

{#if shown.length}
	<div class="conflict">
		<Banner
			kind="error"
			title={t('health.conflict_title', { address: shown.join(', ') })}
			description={t('health.conflict_hint')}
		>
			{#snippet actions()}
				<Button size="sm" onclick={() => (dismissed = [...dismissed, ...shown])}>
					{t('health.conflict_dismiss')}
				</Button>
			{/snippet}
		</Banner>
	</div>
{/if}

<style>
	.conflict {
		padding: var(--space-2) var(--space-3);
		border-block-end: 1px solid var(--border);
	}
</style>
