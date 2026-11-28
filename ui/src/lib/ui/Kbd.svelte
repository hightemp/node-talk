<script lang="ts">
	import { detectPlatform, formatShortcut, type Platform } from './util.ts';

	let { shortcut, platform = detectPlatform() }: { shortcut: string; platform?: Platform } =
		$props();
</script>

<kbd>{formatShortcut(shortcut, platform)}</kbd>

<style>
	kbd {
		display: inline-block;
		padding-inline: 0.4em;
		border: 1px solid var(--border);
		border-block-end-width: 2px;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		color: var(--text-muted);
		font-family: var(--font-sans);
		font-size: var(--text-xs);
		line-height: 1.6;
		white-space: nowrap;
	}
	/* Touch-only devices have no keyboard to press it on (T-1106). */
	@media (hover: none) and (pointer: coarse) {
		kbd {
			display: none;
		}
	}
</style>
