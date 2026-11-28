// Swipe a message to the left to answer it (T-1106). Pure: the bubble
// feeds pointer positions and moves by the returned offset.

/** Past this many pixels a release replies. */
export const SWIPE_REPLY = 56;
/** The bubble never moves further than this. */
export const SWIPE_MAX = 80;
/** Movement before deciding between a swipe and a scroll. */
const SLOP = 8;

export class SwipeTracker {
	#x = 0;
	#y = 0;
	#axis: 'x' | 'y' | null = null;
	#offset = 0;

	start(x: number, y: number): void {
		this.#x = x;
		this.#y = y;
		this.#axis = null;
		this.#offset = 0;
	}

	/** The bubble offset (≤ 0), or null once the gesture is a scroll. */
	move(x: number, y: number): number | null {
		const dx = x - this.#x;
		const dy = y - this.#y;
		if (this.#axis === null && Math.max(Math.abs(dx), Math.abs(dy)) >= SLOP)
			this.#axis = Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
		if (this.#axis === 'y') return null;
		this.#offset = this.#axis === 'x' ? Math.max(-SWIPE_MAX, Math.min(0, dx)) : 0;
		return this.#offset;
	}

	/** Whether the release should reply; resets the gesture. */
	end(): boolean {
		const reply = this.#axis === 'x' && this.#offset <= -SWIPE_REPLY;
		this.#axis = null;
		this.#offset = 0;
		return reply;
	}
}
