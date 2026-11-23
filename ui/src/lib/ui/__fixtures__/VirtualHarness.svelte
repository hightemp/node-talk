<script lang="ts">
	import { untrack } from 'svelte';
	import VirtualList from '../VirtualList.svelte';
	import type { VirtualListApi, VisibleState } from '../virtual.ts';

	interface Row {
		id: string;
		h: number;
	}

	let {
		count = 1000,
		stick = false,
		onreachstart,
		onreachend,
		onvisible
	}: {
		count?: number;
		stick?: boolean;
		onreachstart?: () => void;
		onreachend?: () => void;
		onvisible?: (s: VisibleState) => void;
	} = $props();

	const make = (from: number, to: number): Row[] =>
		Array.from({ length: to - from }, (_, k) => {
			const i = from + k;
			return { id: `m${i}`, h: 30 + (Math.abs(i) % 4) * 15 };
		});

	let first = 0;
	let items = $state<Row[]>(
		make(
			0,
			untrack(() => count)
		)
	);
	let list = $state<VirtualListApi>();

	export function prepend(n: number): void {
		items = [...make(first - n, first), ...items];
		first -= n;
	}
	export function append(n: number): void {
		const last = first + items.length;
		items = [...items, ...make(last, last + n)];
	}
	export function grow(id: string, h: number): void {
		items = items.map((r) => (r.id === id ? { ...r, h } : r));
	}
	export function api(): VirtualListApi {
		return list!;
	}
</script>

<div style="block-size: 300px; display: flex; flex-direction: column">
	<VirtualList
		bind:this={list}
		{items}
		key={(r: Row) => r.id}
		estimate={40}
		stickToBottom={stick}
		label="Messages"
		{onreachstart}
		{onreachend}
		{onvisible}
	>
		{#snippet row(r: Row)}
			<div data-row={r.id} style="block-size: {r.h}px">{r.id}</div>
		{/snippet}
	</VirtualList>
</div>
