<script lang="ts">
	// Palette choice with a live preview of each palette (T-812): a tiny
	// chat drawn in the palette's own colors.
	import { t, type MessageKey } from '#lib/i18n/index.ts';
	import { BUILTIN_PALETTES, type Palette } from '#lib/theme/theme.ts';
	import { mix, readableTextOn } from '#lib/theme/color.ts';

	interface Props {
		label: string;
		palettes: Palette[];
		value: string;
		/** Custom accent overriding the palette's own. */
		accent?: string | null;
		onchange: (id: string) => void;
	}

	let { label, palettes, value, accent = null, onchange }: Props = $props();

	const name = (p: Palette) =>
		BUILTIN_PALETTES.includes(p) ? t(p.label as MessageKey) : p.label;

	function onkeydown(e: KeyboardEvent): void {
		const step =
			e.key === 'ArrowRight' || e.key === 'ArrowDown'
				? 1
				: e.key === 'ArrowLeft' || e.key === 'ArrowUp'
					? -1
					: 0;
		if (!step) return;
		e.preventDefault();
		const i = palettes.findIndex((p) => p.id === value);
		const next = palettes[(i + step + palettes.length) % palettes.length];
		onchange(next.id);
		(e.currentTarget as HTMLElement)
			.querySelector<HTMLElement>(`[data-palette="${next.id}"]`)
			?.focus();
	}
</script>

<div class="picker">
	<span class="label">{label}</span>
	<div class="cards" role="radiogroup" aria-label={label} tabindex="-1" {onkeydown}>
		{#each palettes as p (p.id)}
			{@const a = accent ?? p.colors.accent}
			<button
				type="button"
				role="radio"
				class="card"
				data-palette={p.id}
				aria-checked={p.id === value}
				tabindex={p.id === value ? 0 : -1}
				onclick={() => onchange(p.id)}
			>
				<span
					class="preview"
					aria-hidden="true"
					style:--p-bg={p.colors.bg}
					style:--p-surface={p.colors['surface-1']}
					style:--p-border={p.colors.border}
					style:--p-in={p.colors['bubble-in']}
					style:--p-text={p.colors.text}
					style:--p-muted={p.colors['text-muted']}
					style:--p-out={mix(a, p.colors.bg, p.kind === 'light' ? 0.88 : 0.8)}
					style:--p-accent={a}
					style:--p-accent-text={readableTextOn(a)}
				>
					<span class="bar">
						<span class="dot"></span><span class="line short"></span>
					</span>
					<span class="bubble in">{t('settings.preview_incoming')}</span>
					<span class="bubble out">{t('settings.preview_outgoing')}</span>
					<span class="button">Aa</span>
				</span>
				<span class="name">{name(p)}</span>
			</button>
		{/each}
	</div>
</div>

<style>
	.picker {
		display: grid;
		gap: var(--space-2);
	}
	.label {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
		gap: var(--space-2);
		outline: none;
	}
	.card {
		display: grid;
		gap: var(--space-1);
		padding: var(--space-1);
		border: 2px solid transparent;
		border-radius: var(--radius-lg);
		background: transparent;
		color: var(--text);
		font: inherit;
		text-align: start;
		cursor: pointer;
	}
	.card[aria-checked='true'] {
		border-color: var(--accent);
	}
	.preview {
		display: grid;
		gap: 4px;
		padding: 6px;
		border: 1px solid var(--p-border);
		border-radius: var(--radius-md);
		background: var(--p-bg);
		color: var(--p-text);
		font-size: 10px;
		line-height: 1.3;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 4px;
		padding: 2px 4px;
		border-radius: 4px;
		background: var(--p-surface);
	}
	.dot {
		inline-size: 8px;
		block-size: 8px;
		border-radius: 50%;
		background: var(--p-accent);
	}
	.line {
		block-size: 4px;
		border-radius: 2px;
		background: var(--p-muted);
		opacity: 0.6;
	}
	.short {
		inline-size: 40%;
	}
	.bubble {
		max-inline-size: 85%;
		padding: 2px 6px;
		overflow: hidden;
		border-radius: 6px;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.in {
		justify-self: start;
		background: var(--p-in);
		border: 1px solid var(--p-border);
	}
	.out {
		justify-self: end;
		background: var(--p-out);
	}
	.button {
		justify-self: end;
		padding: 1px 8px;
		border-radius: 999px;
		background: var(--p-accent);
		color: var(--p-accent-text);
		font-weight: 700;
	}
	.name {
		padding-inline: var(--space-1);
		font-size: var(--text-sm);
	}
</style>
