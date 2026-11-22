<script lang="ts">
	// Linux without decorations loses the WM resize border: draw our own.
	import { getCurrentWindow } from '@tauri-apps/api/window';

	type Dir =
		'North' | 'South' | 'East' | 'West' | 'NorthEast' | 'NorthWest' | 'SouthEast' | 'SouthWest';
	const edges: Dir[] = [
		'North',
		'South',
		'East',
		'West',
		'NorthEast',
		'NorthWest',
		'SouthEast',
		'SouthWest'
	];
	const win = getCurrentWindow();
</script>

{#each edges as edge (edge)}
	<div
		class="edge {edge}"
		aria-hidden="true"
		onpointerdown={() => void win.startResizeDragging(edge)}
	></div>
{/each}

<style>
	/* Window edges are physical, not reading direction: logical-ok throughout. */
	.edge {
		position: fixed;
		z-index: var(--z-tooltip);
	}
	.North,
	.South {
		inset-inline: 8px;
		block-size: 4px;
		cursor: ns-resize;
	}
	.North {
		inset-block-start: 0;
	}
	.South {
		inset-block-end: 0;
	}
	.East,
	.West {
		inset-block: 8px;
		inline-size: 4px;
		cursor: ew-resize;
	}
	.East {
		left: auto; /* logical-ok */
		right: 0; /* logical-ok: physical window edge */
	}
	.West {
		left: 0; /* logical-ok: physical window edge */
	}
	.NorthEast,
	.NorthWest,
	.SouthEast,
	.SouthWest {
		inline-size: 8px;
		block-size: 8px;
	}
	.NorthEast {
		top: 0;
		right: 0; /* logical-ok */
		cursor: nesw-resize;
	}
	.NorthWest {
		top: 0;
		left: 0; /* logical-ok */
		cursor: nwse-resize;
	}
	.SouthEast {
		bottom: 0;
		right: 0; /* logical-ok */
		cursor: nwse-resize;
	}
	.SouthWest {
		bottom: 0;
		left: 0; /* logical-ok */
		cursor: nesw-resize;
	}
</style>
