import IconButton from './IconButton.svelte';
import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import Checkbox from './Checkbox.svelte';
import Switch from './Switch.svelte';
import RadioGroup from './RadioGroup.svelte';
import Slider from './Slider.svelte';
import Select from './Select.svelte';
import Harness from './__fixtures__/OverlayHarness.svelte';

describe('form controls', () => {
	it('Checkbox and Switch toggle by click and keyboard', async () => {
		const onchange = vi.fn();
		await render(Checkbox, { label: 'Auto-accept files', checked: false, onchange });
		await page.getByText('Auto-accept files').click();
		expect(onchange).toHaveBeenLastCalledWith(true);
		await expect
			.element(page.getByRole('checkbox', { name: 'Auto-accept files' }))
			.toHaveAttribute('aria-checked', 'true');

		await render(Switch, { label: 'Read receipts', checked: true });
		const sw = page.getByRole('switch', { name: 'Read receipts' });
		await expect.element(sw).toHaveAttribute('aria-checked', 'true');
		(sw.element() as HTMLElement).focus();
		await userEvent.keyboard(' ');
		await expect.element(sw).toHaveAttribute('aria-checked', 'false');
	});

	it('RadioGroup moves with arrow keys', async () => {
		const onchange = vi.fn();
		await render(RadioGroup, {
			label: 'Density',
			value: 'cozy',
			options: [
				{ value: 'compact', label: 'Compact' },
				{ value: 'cozy', label: 'Cozy' },
				{ value: 'comfortable', label: 'Comfortable' }
			],
			onchange
		});
		await expect
			.element(page.getByRole('radio', { name: 'Cozy' }))
			.toHaveAttribute('aria-checked', 'true');
		// One named radio group, no unnamed wrapper (T-1301, UI Automation).
		await expect
			.element(
				page
					.getByRole('radiogroup', { name: 'Density' })
					.getByRole('radio', { name: 'Cozy' })
			)
			.toBeVisible();
		expect(page.getByRole('group').query()).toBeNull();
		(page.getByRole('radio', { name: 'Cozy' }).element() as HTMLElement).focus();
		await userEvent.keyboard('{ArrowDown}');
		expect(onchange).toHaveBeenLastCalledWith('comfortable');
	});

	it('Slider steps with the keyboard and shows the formatted value', async () => {
		const onchange = vi.fn();
		await render(Slider, {
			label: 'UI scale',
			value: 100,
			min: 80,
			max: 150,
			step: 10,
			format: (v: number) => `${v}%`,
			onchange
		});
		await expect.element(page.getByText('100%')).toBeVisible();
		(page.getByRole('slider').element() as HTMLElement).focus();
		await userEvent.keyboard('{ArrowRight}');
		expect(onchange).toHaveBeenLastCalledWith(110);
	});

	it('Select opens, picks an option and reports it', async () => {
		const onchange = vi.fn();
		await render(Select, {
			label: 'Language',
			value: 'en',
			options: [
				{ value: 'en', label: 'English' },
				{ value: 'ru', label: 'Русский' }
			],
			onchange
		});
		await page.getByRole('combobox', { name: 'Language' }).click();
		// The open list is named too, not just the trigger (VoiceOver).
		await expect.element(page.getByRole('listbox', { name: 'Language' })).toBeVisible();
		await page.getByRole('option', { name: 'Русский' }).click();
		expect(onchange).toHaveBeenLastCalledWith('ru');
		await expect
			.element(page.getByRole('combobox', { name: 'Language' }))
			.toHaveTextContent('Русский');
	});
});

describe('overlays', () => {
	it('Dialog opens with a title, traps Escape and restores', async () => {
		await render(Harness);
		await page.getByRole('button', { name: 'Open dialog' }).click();
		const dialog = page.getByRole('dialog', { name: 'Add peer by IP' });
		await expect.element(dialog).toBeVisible();
		await expect.element(dialog).toHaveAccessibleDescription('Enter address and port');
		await userEvent.keyboard('{Escape}');
		await expect.element(dialog).not.toBeInTheDocument();
	});

	it('Dialog close button closes it', async () => {
		await render(Harness);
		await page.getByRole('button', { name: 'Open dialog' }).click();
		await page.getByRole('button', { name: 'Close' }).click();
		await expect.element(page.getByRole('dialog')).not.toBeInTheDocument();
	});

	it('Menu opens from its trigger and runs the chosen item', async () => {
		const { component } = (await render(Harness)) as unknown as {
			component: { getChosen(): string };
		};
		await page.getByRole('button', { name: 'More actions' }).click();
		await expect.element(page.getByRole('menu')).toBeVisible();
		await page.getByRole('menuitem', { name: /Rename/ }).click();
		expect(component.getChosen()).toBe('rename');
		await expect.element(page.getByRole('menu')).not.toBeInTheDocument();
	});

	it('ContextMenu opens on right click', async () => {
		const { component } = (await render(Harness)) as unknown as {
			component: { getChosen(): string };
		};
		await page.getByText('Right-click me').click({ button: 'right' });
		await page.getByRole('menuitem', { name: /Copy text/ }).click();
		expect(component.getChosen()).toBe('copy');
	});

	it('Tooltip shows the label on hover and focus', async () => {
		await render(Harness);
		await page.getByRole('button', { name: 'Send message' }).hover();
		await expect.element(page.getByRole('tooltip')).toHaveTextContent('Send message');
	});

	it('an icon button with its menu open shows no tooltip over the menu', async () => {
		await render(IconButton, { icon: 'more', label: 'More', 'aria-expanded': true });
		await page.getByRole('button', { name: 'More' }).hover();
		await new Promise((r) => setTimeout(r, 600));
		expect(page.getByRole('tooltip').query()).toBeNull();
	});

	it('Tabs switch panels with arrow keys', async () => {
		await render(Harness);
		await expect.element(page.getByText('General panel')).toBeVisible();
		(page.getByRole('tab', { name: 'General' }).element() as HTMLElement).focus();
		await userEvent.keyboard('{ArrowRight}');
		await expect.element(page.getByText('Network panel')).toBeVisible();
	});

	it('Popover toggles its content', async () => {
		await render(Harness);
		await page.getByRole('button', { name: 'Reactions' }).click();
		await expect.element(page.getByText('Pick a reaction')).toBeVisible();
	});

	it('Popover can open without focusing a field (no keyboard on phones)', async () => {
		await render(Harness);
		await page.getByRole('button', { name: 'Emoji' }).click();
		const field = page.getByRole('textbox', { name: 'Search emoji' });
		await expect.element(field).toBeVisible();
		expect(document.activeElement).not.toBe(field.element());
	});
});
