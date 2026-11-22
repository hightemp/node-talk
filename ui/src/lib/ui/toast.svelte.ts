// Toast queue (FR-U4: toasts instead of alert()).

export type ToastKind = 'info' | 'success' | 'error';

export interface ToastInput {
	message: string;
	kind?: ToastKind;
	/** Milliseconds; 0 keeps it until dismissed. */
	duration?: number;
}

export interface Toast {
	id: number;
	message: string;
	kind: ToastKind;
}

const MAX_TOASTS = 5;
const DEFAULT_DURATION = 3500;

export class ToastQueue {
	items = $state<Toast[]>([]);
	#next = 1;

	push({ message, kind = 'info', duration = DEFAULT_DURATION }: ToastInput): number {
		const id = this.#next++;
		this.items = [...this.items, { id, message, kind }].slice(-MAX_TOASTS);
		if (duration > 0) setTimeout(() => this.dismiss(id), duration);
		return id;
	}

	dismiss(id: number): void {
		this.items = this.items.filter((t) => t.id !== id);
	}
}

export const toasts = new ToastQueue();
