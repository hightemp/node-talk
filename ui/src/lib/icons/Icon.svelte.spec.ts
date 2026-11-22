import { describe, expect, it } from 'vitest';
import { render } from 'vitest-browser-svelte';
import Icon from './Icon.svelte';
import { ICONS, type IconName } from './registry.ts';

describe('icons', () => {
	it('every semantic name resolves to a component', () => {
		const names = Object.keys(ICONS) as IconName[];
		expect(names.length).toBeGreaterThan(40);
		for (const name of names) expect(typeof ICONS[name], name).toBe('function');
	});

	it('decorative icons are hidden from assistive tech', async () => {
		const { container } = await render(Icon, { name: 'send' });
		const svg = container.querySelector('svg')!;
		expect(svg.getAttribute('aria-hidden')).toBe('true');
		expect(svg.getAttribute('role')).toBeNull();
		expect(svg.style.inlineSize || svg.getAttribute('width')).toBeTruthy();
	});

	it('labelled icons are announced', async () => {
		const { container } = await render(Icon, {
			name: 'encrypted',
			label: 'Encrypted',
			size: 'lg'
		});
		const svg = container.querySelector('svg')!;
		expect(svg.getAttribute('role')).toBe('img');
		expect(svg.getAttribute('aria-label')).toBe('Encrypted');
		expect(svg.getAttribute('aria-hidden')).toBeNull();
	});
});
