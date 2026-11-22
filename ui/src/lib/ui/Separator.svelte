<script lang="ts">
	let { orientation = 'horizontal' }: { orientation?: 'horizontal' | 'vertical' } = $props();
</script>

<div class="sep {orientation}" role="separator" aria-orientation={orientation}></div>

<style>
	.sep {
		background: var(--border);
		flex: none;
	}
	.horizontal {
		block-size: 1px;
		inline-size: 100%;
	}
	.vertical {
		inline-size: 1px;
		align-self: stretch;
	}
</style>
