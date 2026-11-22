// Shell bootstrap: browser lockdown wired to the app (T-707).
import { call, commands } from '#lib/ipc/index.ts';
import { toasts } from '#lib/ui/toast.svelte.ts';
import { detectPlatform } from '#lib/ui/util.ts';
import type { ThemeController } from '#lib/theme/index.ts';
import { installLockdown } from './lockdown.ts';
import { inputMenu } from './input-menu.svelte.ts';

export { signalReady } from './ready.ts';
export { inputMenu } from './input-menu.svelte.ts';

export { shortcuts, ShortcutRegistry } from './shortcuts.ts';

const ZOOM_STEP = 10;

export type ZoomAction = 'zoom-in' | 'zoom-out' | 'zoom-reset';

/** New UI scale (percent) after a zoom action, clamped to 80–150. */
export function zoomScale(current: number, action: ZoomAction): number {
	const next =
		action === 'zoom-reset' ? 100 : current + (action === 'zoom-in' ? ZOOM_STEP : -ZOOM_STEP);
	return Math.min(150, Math.max(80, next));
}

export function applyZoom(theme: ThemeController, action: ZoomAction): void {
	void theme.update({ scale: zoomScale(theme.settings.scale, action) });
}

export function startShell(theme: ThemeController): () => void {
	return installLockdown(window, {
		platform: detectPlatform(),
		dev: import.meta.env.DEV,
		onZoom: (action) => applyZoom(theme, action),
		onOpenUrl: (url) => {
			call(commands.openUrl(url)).catch((e: unknown) =>
				toasts.push({ message: String((e as Error).message ?? e), kind: 'error' })
			);
		},
		onInputMenu: (target, x, y) => inputMenu.show(target, x, y)
	});
}
