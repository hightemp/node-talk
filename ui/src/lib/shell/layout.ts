// Responsive layout rules (T-710, FR-U2). Pure and unit-tested.

export type LayoutMode = 'wide' | 'medium' | 'narrow';

/** ≥ 1100: all columns · 720–1099: right panel overlays · < 720: stacked. */
export function layoutMode(width: number): LayoutMode {
	if (width >= 1100) return 'wide';
	if (width >= 720) return 'medium';
	return 'narrow';
}

export interface WidthRule {
	min: number;
	max: number;
	initial: number;
}

export const LIST_WIDTH: WidthRule = { min: 240, max: 480, initial: 300 };
export const PANEL_WIDTH: WidthRule = { min: 280, max: 520, initial: 340 };

export function clampWidth(value: number, rule: WidthRule): number {
	if (!Number.isFinite(value)) return rule.initial;
	return Math.min(rule.max, Math.max(rule.min, Math.round(value)));
}

/**
 * The content area fills the window for an open chat and the other
 * sections; the "select a chat" state stays centred. `chatOpen` means the
 * peer exists: a removed one leaves only the empty state (T-1613).
 */
export function stretchContent(section: string, chatOpen: boolean): boolean {
	return section !== 'chats' || chatOpen;
}
