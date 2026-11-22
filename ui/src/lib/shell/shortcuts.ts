// Keyboard shortcut registry (T-711, FR-U6). Specs use `Mod` for the
// platform's primary modifier (Cmd on macOS, Ctrl elsewhere) and match on
// the physical key when the layout is not Latin (Ctrl+K on a Russian
// layout still opens the palette).
import { detectPlatform, type Platform } from '#lib/ui/util.ts';

export interface KeyEventLike {
	key: string;
	code?: string;
	ctrlKey: boolean;
	metaKey: boolean;
	shiftKey: boolean;
	altKey: boolean;
	isComposing?: boolean;
	target?: EventTarget | null;
}

const CODE_KEYS: Record<string, string> = {
	Comma: ',',
	Period: '.',
	Slash: '/',
	Semicolon: ';',
	Quote: "'",
	BracketLeft: '[',
	BracketRight: ']',
	Backslash: '\\',
	Backquote: '`',
	Minus: '-',
	Equal: '='
};

/** Lower-case Latin key of an event; physical key if the layout is not Latin. */
export function latinKey(e: Pick<KeyEventLike, 'key' | 'code'>): string {
	const { key, code } = e;
	if (key.length !== 1) return key;
	if (key.charCodeAt(0) < 128) return key.toLowerCase();
	if (code?.startsWith('Key')) return code.slice(3).toLowerCase();
	if (code?.startsWith('Digit')) return code.slice(5);
	return (code && CODE_KEYS[code]) ?? key.toLowerCase();
}

const isMac = (p: Platform) => p === 'macos' || p === 'ios';

/** US-layout key of the physical key pressed, if known. */
export function physicalKey(e: Pick<KeyEventLike, 'code'>): string | undefined {
	const code = e.code;
	if (!code) return undefined;
	if (code.startsWith('Key')) return code.slice(3).toLowerCase();
	if (code.startsWith('Digit')) return code.slice(5);
	return CODE_KEYS[code];
}

/**
 * Whether `e` is exactly the shortcut `spec` (e.g. `Mod+Shift+F`). With
 * `physical`, the key is compared by position on a US layout instead.
 */
export function matchesShortcut(
	e: KeyEventLike,
	spec: string,
	platform: Platform,
	physical = false
): boolean {
	const parts = spec.split('+');
	// `Mod++` would be ambiguous; specs use `=` for zoom-in.
	const key = parts.pop() ?? '';
	const mac = isMac(platform);
	const want = {
		ctrl: parts.includes('Ctrl') || (!mac && parts.includes('Mod')),
		meta: mac && parts.includes('Mod'),
		alt: parts.includes('Alt'),
		shift: parts.includes('Shift')
	};
	if (
		e.ctrlKey !== want.ctrl ||
		e.metaKey !== want.meta ||
		e.altKey !== want.alt ||
		e.shiftKey !== want.shift
	)
		return false;
	const got = physical ? physicalKey(e) : latinKey(e);
	return key.length === 1 ? got === key.toLowerCase() : got === key;
}

/** Text inputs swallow plain keys; only modifier shortcuts work there. */
export function isTypingTarget(t: EventTarget | null | undefined): boolean {
	const el = t as { tagName?: string; type?: string; isContentEditable?: boolean } | null;
	if (!el?.tagName) return false;
	if (el.isContentEditable) return true;
	if (el.tagName === 'TEXTAREA') return true;
	return (
		el.tagName === 'INPUT' &&
		!['checkbox', 'radio', 'range', 'button', 'submit'].includes(el.type ?? 'text')
	);
}

export interface Shortcut {
	id: string;
	/** One or more specs; the first one is shown in menus and help. */
	keys: string[];
	run: (e: KeyEventLike) => void;
	when?: () => boolean;
}

export class ShortcutRegistry {
	private items: Shortcut[] = [];

	constructor(readonly platform: Platform) {}

	register(s: Shortcut): () => void {
		this.items.push(s);
		return () => {
			this.items = this.items.filter((x) => x !== s);
		};
	}

	list(): Shortcut[] {
		return [...this.items];
	}

	/** Runs the matching shortcut; true when one handled the event. */
	handle(e: KeyEventLike): boolean {
		if (e.isComposing) return false;
		// By character first; then by physical key (punctuation on
		// non-Latin layouts, e.g. Ctrl+/ on a Russian keyboard types ".").
		return this.dispatch(e, false) || this.dispatch(e, true);
	}

	private dispatch(e: KeyEventLike, physical: boolean): boolean {
		const typing = isTypingTarget(e.target);
		for (let i = this.items.length - 1; i >= 0; i--) {
			const s = this.items[i];
			const spec = s.keys.find((k) => matchesShortcut(e, k, this.platform, physical));
			if (!spec) continue;
			const plain = !/(^|\+)(Mod|Ctrl|Alt)\+/.test(spec);
			if (typing && plain) continue;
			if (s.when && !s.when()) continue;
			s.run(e);
			return true;
		}
		return false;
	}

	/** Listens on `win`; returns the uninstaller. */
	install(win: Window): () => void {
		const onKeyDown = (e: Event) => {
			if (this.handle(e as KeyboardEvent)) e.preventDefault();
		};
		win.addEventListener('keydown', onKeyDown);
		return () => win.removeEventListener('keydown', onKeyDown);
	}
}

/** App-wide registry; features register scoped shortcuts here. */
export const shortcuts = new ShortcutRegistry(detectPlatform());
