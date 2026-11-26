import type { IconName } from '#lib/icons/index.ts';

/** One entry of a dropdown or context menu. */
export type MenuEntry =
	| {
			id: string;
			label: string;
			icon?: IconName;
			/** Shortcut spec shown at the end, e.g. `Mod+C`. */
			shortcut?: string;
			danger?: boolean;
			disabled?: boolean;
			/** Second line, e.g. why the item is disabled (FR-C12). */
			hint?: string;
			onSelect: () => void;
	  }
	| { separator: true };

export const isSeparator = (e: MenuEntry): e is { separator: true } => 'separator' in e;
