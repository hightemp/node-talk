// Composer logic (T-804): send key handling, v1 reply quotes, length limit.
import type { Platform } from '#lib/ui/util.ts';

/** Same as the core's `chat::MAX_TEXT_CHARS`. */
export const MAX_TEXT_CHARS = 16_000;
/** The counter appears with this many characters left. */
const COUNTER_AT = 500;
const QUOTE_CHARS = 120;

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

/** Reply to a v1 peer: a one-line `> author: text` quote above the answer. */
export function quoteReply(author: string, original: string, text: string): string {
	const flat = original.replace(/\s+/g, ' ').trim();
	const chars = [...flat];
	const quote =
		chars.length > QUOTE_CHARS ? chars.slice(0, QUOTE_CHARS - 3).join('') + '…' : flat;
	return `> ${author}: ${quote}\n${text}`;
}

export function lengthState(text: string): { show: boolean; over: boolean; remaining: number } {
	const remaining = MAX_TEXT_CHARS - [...text].length;
	return { show: remaining <= COUNTER_AT, over: remaining < 0, remaining };
}
