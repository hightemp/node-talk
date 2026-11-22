<script lang="ts">
	// Keyboard shortcuts sheet (T-711, FR-U6), opened with Ctrl/Cmd+/.
	import { t } from '#lib/i18n/index.ts';
	import { Dialog, Kbd, detectPlatform, type Platform } from '#lib/ui/index.ts';
	import { COMMAND_GROUPS, GROUP_LABELS, type Command } from './commands.ts';

	interface Props {
		open?: boolean;
		commands: Command[];
		platform?: Platform;
	}

	let { open = $bindable(false), commands, platform = detectPlatform() }: Props = $props();

	const groups = $derived(
		COMMAND_GROUPS.map((group) => ({
			group,
			items: commands.filter((c) => c.group === group && c.keys?.length)
		})).filter((g) => g.items.length)
	);
</script>

<Dialog bind:open title={t('shortcuts.title')}>
	<div class="groups">
		{#each groups as g (g.group)}
			<section>
				<h3>{t(GROUP_LABELS[g.group])}</h3>
				<dl>
					{#each g.items as c (c.id)}
						<div class="row">
							<dt>{c.title()}</dt>
							<dd>
								{#each c.keys ?? [] as k, i (k)}
									{#if i > 0}<span class="or">{t('shortcuts.or')}</span>{/if}
									<Kbd shortcut={k} {platform} />
								{/each}
							</dd>
						</div>
					{/each}
				</dl>
			</section>
		{/each}
	</div>
</Dialog>

<style>
	.groups {
		display: grid;
		gap: var(--space-4);
	}
	h3 {
		margin: 0 0 var(--space-2);
		color: var(--text-muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	dl {
		display: grid;
		gap: var(--space-1);
		margin: 0;
	}
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		padding-block: var(--space-1);
	}
	dt {
		color: var(--text);
	}
	dd {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		margin: 0;
	}
	.or {
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
</style>
