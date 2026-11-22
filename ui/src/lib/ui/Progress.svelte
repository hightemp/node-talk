<script lang="ts">
	interface Props {
		/** 0..1, or null for indeterminate. */
		value: number | null;
		label: string;
	}

	let { value, label }: Props = $props();
	const pct = $derived(value === null ? null : Math.round(Math.min(1, Math.max(0, value)) * 100));
</script>

<div
	class="progress"
	role="progressbar"
	aria-label={label}
	aria-valuemin={pct === null ? undefined : 0}
	aria-valuemax={pct === null ? undefined : 100}
	aria-valuenow={pct ?? undefined}
>
	<div
		class="bar"
		class:indeterminate={pct === null}
		style:inline-size={pct === null ? undefined : `${pct}%`}
	></div>
</div>

<style>
	.progress {
		position: relative;
		inline-size: 100%;
		block-size: 4px;
		overflow: hidden;
		border-radius: var(--radius-full);
		background: var(--surface-3);
	}
	.bar {
		block-size: 100%;
		background: var(--accent);
		transition: inline-size var(--dur-normal) var(--ease-out);
	}
	.indeterminate {
		inline-size: 35%;
		animation: slide 1.2s var(--ease-out) infinite;
	}
	@keyframes slide {
		from {
			transform: translateX(-100%);
		}
		to {
			transform: translateX(300%);
		}
	}
</style>
