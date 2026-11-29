<script lang="ts">
	// Command palette (T-711, FR-U5): go to a peer or run a command.
	// Keyboard navigation and ARIA come from bits-ui Command; ranking is ours.
	import { Command, Dialog } from 'bits-ui';
	import { t } from '#lib/i18n/index.ts';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import { Avatar, Kbd, detectPlatform, type Platform } from '#lib/ui/index.ts';
	import { rank } from './search.ts';
	import { COMMAND_GROUPS, GROUP_LABELS, type Command as AppCommand } from './commands.ts';

	interface PeerEntry {
		id: string;
		name: string;
		online: boolean;
	}

	interface Props {
		open?: boolean;
		commands: AppCommand[];
		peers: PeerEntry[];
		onopenchat: (peerId: string) => void;
		platform?: Platform;
	}

	let {
		open = $bindable(false),
		commands,
		peers,
		onopenchat,
		platform = detectPlatform()
	}: Props = $props();

	interface Entry {
		value: string;
		title: string;
		keywords?: string[];
		group: 'peers' | AppCommand['group'];
		icon?: IconName;
		keys?: string[];
		peer?: PeerEntry;
		run: () => void;
	}

	const LIMIT = 50;
	let query = $state('');

	const entries = $derived<Entry[]>([
		...peers.map((p) => ({
			value: `peer:${p.id}`,
			title: p.name,
			keywords: [p.id],
			group: 'peers' as const,
			peer: p,
			run: () => onopenchat(p.id)
		})),
		...commands
			.filter((c) => !c.hidden && (!c.when || c.when()))
			.map((c) => ({
				value: `cmd:${c.id}`,
				title: c.title(),
				group: c.group,
				icon: c.icon,
				keys: c.keys,
				run: c.run
			}))
	]);

	const results = $derived(rank(entries, query, LIMIT));
	/** Grouped when browsing; one ranked list while searching. */
	const sections = $derived(
		query.trim()
			? [{ group: null, items: results }]
			: (['peers', ...COMMAND_GROUPS] as const)
					.map((group) => ({ group, items: results.filter((e) => e.group === group) }))
					.filter((s) => s.items.length)
	);

	function choose(entry: Entry): void {
		open = false;
		// Run after the dialog has closed and returned focus.
		setTimeout(entry.run, 0);
	}

	$effect(() => {
		if (!open) query = '';
	});
</script>

<Dialog.Root bind:open>
	<Dialog.Portal>
		<Dialog.Overlay class="cmdk-overlay" />
		<Dialog.Content class="cmdk" aria-label={t('palette.label')}>
			<Dialog.Title class="cmdk-title">{t('palette.label')}</Dialog.Title>
			<Command.Root shouldFilter={false} loop label={t('palette.label')}>
				<div class="field">
					<Icon name="search" size="md" />
					<Command.Input
						class="cmdk-input"
						placeholder={t('palette.placeholder')}
						bind:value={query}
						autocomplete="off"
						spellcheck={false}
					/>
				</div>
				<Command.List class="cmdk-list" aria-label={t('palette.results')}>
					<Command.Viewport>
						<Command.Empty class="cmdk-empty">{t('palette.empty')}</Command.Empty>
						{#each sections as section (section.group ?? 'results')}
							<Command.Group>
								{#if section.group}
									<Command.GroupHeading class="cmdk-heading">
										{t(GROUP_LABELS[section.group])}
									</Command.GroupHeading>
								{/if}
								<Command.GroupItems>
									{#each section.items as entry (entry.value)}
										<Command.Item
											class="cmdk-item"
											value={entry.value}
											onSelect={() => choose(entry)}
										>
											{#if entry.peer}
												<Avatar
													id={entry.peer.id}
													name={entry.peer.name}
													online={entry.peer.online}
													size="sm"
													decorative
												/>
											{:else}
												<span class="icon">
													{#if entry.icon}<Icon
															name={entry.icon}
															size="sm"
														/>{/if}
												</span>
											{/if}
											<span class="title">{entry.title}</span>
											{#if entry.keys?.length}
												<Kbd shortcut={entry.keys[0]} {platform} />
											{/if}
										</Command.Item>
									{/each}
								</Command.GroupItems>
							</Command.Group>
						{/each}
					</Command.Viewport>
				</Command.List>
			</Command.Root>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	:global(.cmdk-overlay) {
		position: fixed;
		inset: 0;
		z-index: var(--z-dialog);
		background: var(--overlay);
	}
	:global(.cmdk) {
		position: fixed;
		z-index: var(--z-dialog);
		inset-block-start: 12vh;
		inset-inline-start: 50%;
		translate: -50% 0;
		display: flex;
		flex-direction: column;
		inline-size: min(92vw, 560px);
		max-block-size: 70vh;
		overflow: hidden;
		border: 1px solid var(--border);
		border-radius: var(--radius-xl);
		background: var(--surface-1);
		color: var(--text);
		box-shadow: 0 24px 64px var(--shadow);
		outline: none;
	}
	:global(.cmdk-title) {
		position: absolute;
		inline-size: 1px;
		block-size: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	.field {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding-inline: var(--space-4);
		border-block-end: 1px solid var(--border);
		color: var(--text-muted);
	}
	:global(.cmdk-input) {
		flex: 1;
		min-inline-size: 0;
		padding-block: var(--space-3);
		border: none;
		background: transparent;
		color: var(--text);
		font: inherit;
		font-size: var(--text-md);
		outline: none;
	}
	:global(.cmdk-list) {
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: var(--space-2);
	}
	:global(.cmdk-heading) {
		padding: var(--space-2) var(--space-2) var(--space-1);
		color: var(--text-muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	:global(.cmdk-item) {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-2);
		border-radius: var(--radius-md);
		cursor: pointer;
	}
	:global(.cmdk-item[data-selected]) {
		background: var(--accent-soft);
	}
	.icon {
		display: inline-grid;
		place-items: center;
		inline-size: 24px;
		color: var(--text-muted);
	}
	.title {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	:global(.cmdk-empty) {
		padding: var(--space-6) var(--space-2);
		color: var(--text-muted);
		text-align: center;
	}
</style>
