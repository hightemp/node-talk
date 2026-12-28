// Thumbnails for the Files grid (T-1509): fetched only for tiles in view,
// a few at a time, once per key; a tile that scrolls away before its turn
// is dropped from the queue. `null` means "no thumbnail" (not a picture,
// no right, peer without the cap): the tile keeps its icon.
import { SvelteMap } from 'svelte/reactivity';

type Fetch = () => Promise<string | null>;

interface Job {
	key: string;
	fetch: Fetch;
	resolve: (v: string | null) => void;
}

export class ThumbLoader {
	/** Answers by key: a data URL or `null`. */
	readonly #done = new SvelteMap<string, string | null>();
	#waiting = new Map<string, Promise<string | null>>();
	#queue: Job[] = [];
	#running = 0;
	#generation = 0;

	constructor(private readonly parallel = 4) {}

	/** The answer for `key`; `undefined` while unknown. */
	get(key: string): string | null | undefined {
		return this.#done.get(key);
	}

	request(key: string, fetch: Fetch): Promise<string | null> {
		if (this.#done.has(key)) return Promise.resolve(this.#done.get(key) ?? null);
		const waiting = this.#waiting.get(key);
		if (waiting) return waiting;
		const p = new Promise<string | null>((resolve) => {
			this.#queue.push({ key, fetch, resolve });
		});
		this.#waiting.set(key, p);
		this.#pump();
		return p;
	}

	/** A tile left the view: forget it unless it is already being made. */
	cancel(key: string): void {
		const i = this.#queue.findIndex((j) => j.key === key);
		if (i < 0) return;
		const [job] = this.#queue.splice(i, 1);
		this.#waiting.delete(key);
		job.resolve(null);
	}

	/** Another location: nothing of the old one is kept. */
	clear(): void {
		this.#generation++;
		for (const j of this.#queue) j.resolve(null);
		this.#queue = [];
		this.#waiting.clear();
		this.#done.clear();
	}

	#pump(): void {
		while (this.#running < this.parallel && this.#queue.length) {
			const job = this.#queue.shift();
			if (!job) return;
			this.#running++;
			const gen = this.#generation;
			void job
				.fetch()
				.catch(() => null)
				.then((v) => {
					this.#running--;
					if (gen === this.#generation) {
						this.#done.set(job.key, v);
						this.#waiting.delete(job.key);
					}
					job.resolve(v);
					this.#pump();
				});
		}
	}
}
