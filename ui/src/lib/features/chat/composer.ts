// Composer logic (T-804): send key handling and the length limit. v1
// reply quotes are built by the core at send time (T-905).
import type { Platform } from '#lib/ui/util.ts';

/** Same as the core's `chat::MAX_TEXT_CHARS`. */
export const MAX_TEXT_CHARS = 16_000;
/** The counter appears with this many characters left. */
const COUNTER_AT = 500;

export type SendKey = 'enter' | 'mod_enter';
export const SEND_KEY_SETTING = 'chat.send_key';

interface KeyLike {
	key: string;
	ctrlKey: boolean;
	metaKey: boolean;
	shiftKey: boolean;
	altKey: boolean;
	isComposing?: boolean;
}

export function composerKey(
	e: KeyLike,
	mode: SendKey,
	platform: Platform
): 'send' | 'newline' | null {
	if (e.key !== 'Enter' || e.isComposing) return null;
	const mod = platform === 'macos' || platform === 'ios' ? e.metaKey : e.ctrlKey;
	if (mod) return 'send';
	if (mode === 'enter') return e.shiftKey ? 'newline' : 'send';
	return 'newline';
}

/** Text that Markdown would format (T-1004 warns v1 peers see it raw). */
export function looksLikeMarkdown(text: string): boolean {
	return /(\*\*|__|~~|`|\[[^\]\n]+\]\([^)\s]+\)|^\s{0,3}(?:[-*+]|\d+\.|>|#{1,6})\s)/m.test(text);
}

export function lengthState(text: string): { show: boolean; over: boolean; remaining: number } {
	const remaining = MAX_TEXT_CHARS - [...text].length;
	return { show: remaining <= COUNTER_AT, over: remaining < 0, remaining };
}
