// Copy to the system clipboard: the Tauri plugin in the app (works
// without a user gesture and on Android), the web API in browser dev.
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { t } from '#lib/i18n/index.ts';
import { isTauri } from '#lib/stores/app.ts';
import { toasts } from '#lib/ui/toast.svelte.ts';

export async function copyText(text: string, opts: { toast?: boolean } = {}): Promise<boolean> {
	try {
		if (isTauri()) await writeText(text);
		else await navigator.clipboard.writeText(text);
		if (opts.toast !== false) toasts.push({ message: t('common.copied'), kind: 'success' });
		return true;
	} catch (e) {
		toasts.push({ message: t('common.copy_failed', { error: String(e) }), kind: 'error' });
		return false;
	}
}
