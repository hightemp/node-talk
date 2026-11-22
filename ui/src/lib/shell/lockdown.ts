// Frontend half of the browser lockdown (T-707, FR-U4). The backend half
// (navigation guard, zoom hotkeys off, drag-drop events) lives in
// src-tauri; see docs/ARCHITECTURE.md §5.1.
import type { Platform } from '#lib/ui/util.ts';
import { latinKey } from './shortcuts.ts';

export interface KeyLike {
	key: string;
	code?: string;
	ctrlKey: boolean;
	metaKey: boolean;
	shiftKey: boolean;
	altKey: boolean;
}

export type KeyAction = 'block' | 'zoom-in' | 'zoom-out' | 'zoom-reset' | null;

const isMac = (p: Platform) => p === 'macos' || p === 'ios';

/** Browser shortcuts blocked with the primary modifier (Ctrl / Cmd). */
const MOD_BLOCKED = new Set(['r', 'p', 'f', 'g', 's', 'u', 'j', 'o', 'n', 't', 'w', 'h', 'd']);

/** What to do with a keydown that the WebView would otherwise handle. */
export function keyAction(e: KeyLike, platform: Platform, dev: boolean): KeyAction {
	const mod = isMac(platform) ? e.metaKey : e.ctrlKey;
	const key = latinKey(e);
	if (mod && (key === '=' || key === '+')) return 'zoom-in';
	if (mod && (key === '-' || key === '_')) return 'zoom-out';
	if (mod && key === '0') return 'zoom-reset';
	const devtools =
		key === 'F12' || (mod && e.shiftKey && (key === 'i' || key === 'j' || key === 'c'));
	if (devtools) return dev ? null : 'block';
	if (key === 'F5' || key === 'F7' || key === 'BrowserBack' || key === 'BrowserForward')
		return 'block';
	if (e.altKey && (key === 'ArrowLeft' || key === 'ArrowRight')) return 'block';
	if (mod && !e.altKey && MOD_BLOCKED.has(key)) {
		// Ctrl/Cmd+W, N, T, O, H, D: the browser chrome actions we never want.
		return 'block';
	}
	return null;
}

export interface LockdownOptions {
	platform: Platform;
	dev: boolean;
	onZoom: (action: 'zoom-in' | 'zoom-out' | 'zoom-reset') => void;
	onOpenUrl: (url: string) => void;
	/** Context menu requested on a text field (show cut/copy/paste). */
	onInputMenu: (target: HTMLInputElement | HTMLTextAreaElement, x: number, y: number) => void;
}

const isTextField = (t: EventTarget | null): t is HTMLInputElement | HTMLTextAreaElement =>
	t instanceof HTMLTextAreaElement ||
	(t instanceof HTMLInputElement &&
		!['checkbox', 'radio', 'range', 'button', 'submit'].includes(t.type));

/** Installs the global listeners; returns a function that removes them. */
export function installLockdown(win: Window, o: LockdownOptions): () => void {
	const doc = win.document;
	const onContextMenu = (e: MouseEvent) => {
		// Components with their own menu (bits-ui ContextMenu) already handled it.
		if (e.defaultPrevented) return;
		e.preventDefault();
		if (isTextField(e.target)) o.onInputMenu(e.target, e.clientX, e.clientY);
	};
	const onKeyDown = (e: KeyboardEvent) => {
		const action = keyAction(e, o.platform, o.dev);
		if (!action) return;
		e.preventDefault();
		if (action !== 'block') o.onZoom(action);
	};
	const onWheel = (e: WheelEvent) => {
		if (e.ctrlKey) e.preventDefault(); // pinch / ctrl+wheel zoom
	};
	const onGesture = (e: Event) => e.preventDefault(); // Safari pinch
	const onDrag = (e: DragEvent) => e.preventDefault(); // drops arrive as Tauri events
	const onClick = (e: MouseEvent) => {
		const a = (e.target as Element | null)?.closest?.('a[href]');
		if (!(a instanceof HTMLAnchorElement) || e.defaultPrevented) return;
		const href = a.getAttribute('href') ?? '';
		if (href.startsWith('#')) return;
		e.preventDefault();
		o.onOpenUrl(a.href);
	};
	const opts = { capture: false } as const;
	win.addEventListener('contextmenu', onContextMenu, opts);
	win.addEventListener('keydown', onKeyDown, { capture: true });
	win.addEventListener('wheel', onWheel, { passive: false });
	doc.addEventListener('gesturestart', onGesture);
	win.addEventListener('dragover', onDrag);
	win.addEventListener('drop', onDrag);
	win.addEventListener('click', onClick);
	return () => {
		win.removeEventListener('contextmenu', onContextMenu, opts);
		win.removeEventListener('keydown', onKeyDown, { capture: true });
		win.removeEventListener('wheel', onWheel);
		doc.removeEventListener('gesturestart', onGesture);
		win.removeEventListener('dragover', onDrag);
		win.removeEventListener('drop', onDrag);
		win.removeEventListener('click', onClick);
	};
}
