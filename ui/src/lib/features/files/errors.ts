// Errors of the Files section in words (T-1612): a peer's share answers
// with codes ("the peer answered: Exists"); the kind says what happened.
import { t } from '#lib/i18n/index.ts';
import { ApiErrorException } from '#lib/ipc/index.ts';

/** What to tell the user about `e`, naming the item when known. */
export function fileError(e: unknown, name?: string): string {
	if (e instanceof ApiErrorException) {
		switch (e.kind) {
			case 'exists':
				return name ? t('files_screen.exists', { name }) : t('files_screen.exists_any');
			case 'denied':
				return name ? t('files_screen.denied', { name }) : t('files_screen.denied_any');
			case 'not_found':
				return name ? t('files_screen.gone', { name }) : t('files_screen.gone_any');
			case 'network':
				return t('files_screen.no_answer');
		}
	}
	return e instanceof Error ? e.message : String(e);
}
