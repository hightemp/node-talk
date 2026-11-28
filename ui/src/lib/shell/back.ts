// Android back button / gesture (T-1106). MainActivity asks
// `window.nodetalkBack()`; `false` sends the app to the background.
import type { NavState } from './nav.svelte.ts';

/** Open overlays that Escape closes (bits-ui dialogs, menus, popovers). */
const OVERLAY = [
	'[role="dialog"][data-state="open"]',
	'[role="alertdialog"][data-state="open"]',
	'[role="menu"][data-state="open"]',
	'[data-popover-content][data-state="open"]'
].join(',');

/** Closes the topmost overlay, else steps back in the app. */
export function handleBack(nav: Pick<NavState, 'back'>, doc: Document = document): boolean {
	if (doc.querySelector(OVERLAY)) {
		const target = doc.activeElement ?? doc.body;
		target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
		return true;
	}
	return nav.back();
}

declare global {
	interface Window {
		nodetalkBack?: () => boolean;
	}
}

/** Exposes `handleBack` to the native side; returns the uninstaller. */
export function installBack(nav: Pick<NavState, 'back'>): () => void {
	window.nodetalkBack = () => handleBack(nav);
	return () => {
		delete window.nodetalkBack;
	};
}
