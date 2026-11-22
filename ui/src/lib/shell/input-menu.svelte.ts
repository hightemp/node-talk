// State and actions of the custom text-field context menu (T-707).
export type TextField = HTMLInputElement | HTMLTextAreaElement;

export interface ClipboardLike {
	readText(): Promise<string>;
	writeText(text: string): Promise<void>;
}

/** Replaces the current selection with `text` and notifies bindings. */
export function insertText(field: TextField, text: string): void {
	const start = field.selectionStart ?? field.value.length;
	const end = field.selectionEnd ?? start;
	field.setRangeText(text, start, end, 'end');
	field.dispatchEvent(new Event('input', { bubbles: true }));
}

export class InputMenuState {
	open = $state(false);
	x = $state(0);
	y = $state(0);
	target = $state<TextField | null>(null);
	hasSelection = $state(false);

	show(target: TextField, x: number, y: number): void {
		this.target = target;
		this.x = x;
		this.y = y;
		this.hasSelection = (target.selectionEnd ?? 0) > (target.selectionStart ?? 0);
		this.open = true;
	}

	#selected(): string {
		const t = this.target;
		if (!t) return '';
		return t.value.slice(t.selectionStart ?? 0, t.selectionEnd ?? 0);
	}

	async copy(clipboard: ClipboardLike): Promise<void> {
		const text = this.#selected();
		if (text) await clipboard.writeText(text);
	}

	async cut(clipboard: ClipboardLike): Promise<void> {
		const t = this.target;
		const text = this.#selected();
		if (!t || !text || t.readOnly || t.disabled) return;
		await clipboard.writeText(text);
		insertText(t, '');
	}

	async paste(clipboard: ClipboardLike): Promise<void> {
		const t = this.target;
		if (!t || t.readOnly || t.disabled) return;
		insertText(t, await clipboard.readText());
		t.focus();
	}

	selectAll(): void {
		this.target?.focus();
		this.target?.select();
	}
}

export const inputMenu = new InputMenuState();
