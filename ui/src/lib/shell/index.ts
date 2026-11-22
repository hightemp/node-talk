// Shell bootstrap: browser lockdown wired to the app (T-707).
import { call, commands } from '#lib/ipc/index.ts';
import { toasts } from '#lib/ui/toast.svelte.ts';
import { detectPlatform } from '#lib/ui/util.ts';
import type { ThemeController } from '#lib/theme/index.ts';
import { installLockdown } from './lockdown.ts';
import { inputMenu } from './input-menu.svelte.ts';

export { signalReady } from './ready.ts';
export { inputMenu } from './input-menu.svelte.ts';

const ZOOM_STEP = 10;

export function startShell(theme: ThemeController): () => void {
	return installLockdown(window, {
		platform: detectPlatform(),
		dev: import.meta.env.DEV,
		onZoom: (action) => {
			const current = theme.settings.scale;
			const next =
				action === 'zoom-reset'
					? 100
					: current + (action === 'zoom-in' ? ZOOM_STEP : -ZOOM_STEP);
			void theme.update({ scale: Math.min(150, Math.max(80, next)) });
		},
		onOpenUrl: (url) => {
			call(commands.openUrl(url)).catch((e: unknown) =>
				toasts.push({ message: String((e as Error).message ?? e), kind: 'error' })
			);
		},
		onInputMenu: (target, x, y) => inputMenu.show(target, x, y)
	});
}
