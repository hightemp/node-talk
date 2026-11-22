import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page, userEvent } from 'vitest/browser';
import { createRawSnippet } from 'svelte';
import Button from './Button.svelte';
import IconButton from './IconButton.svelte';
import Input from './Input.svelte';
import Textarea from './Textarea.svelte';
import NumberInput from './NumberInput.svelte';
import Avatar from './Avatar.svelte';
import Progress from './Progress.svelte';
import EmptyState from './EmptyState.svelte';
import Kbd from './Kbd.svelte';

const text = (s: string) => createRawSnippet(() => ({ render: () => `<span>${s}</span>` }));

describe('basic components', () => {
	it('Button clicks, disables and shows busy state', async () => {
		const onclick = vi.fn();
		const { rerender } = await render(Button, { onclick, children: text('Send') });
		await page.getByRole('button', { name: 'Send' }).click();
		expect(onclick).toHaveBeenCalledOnce();
		await rerender({ onclick, children: text('Send'), loading: true });
		const btn = page.getByRole('button', { name: 'Send' });
		await expect.element(btn).toHaveAttribute('aria-busy', 'true');
		await expect.element(btn).toBeDisabled();
	});

	it('IconButton requires an accessible label', async () => {
		await render(IconButton, { icon: 'send', label: 'Send message' });
		await expect.element(page.getByRole('button', { name: 'Send message' })).toBeVisible();
	});

	it('Input links label, hint and error', async () => {
		await render(Input, {
			label: 'Display name',
			hint: 'Shown to peers',
			error: 'Required',
			value: ''
		});
		const input = page.getByLabelText('Display name');
		await expect.element(input).toHaveAttribute('aria-invalid', 'true');
		await expect.element(input).toHaveAccessibleDescription(/Required/);
		await userEvent.type(input, 'Desk');
		await expect.element(input).toHaveValue('Desk');
	});

	it('Textarea grows with content up to maxRows', async () => {
		await render(Textarea, { label: 'Message', value: '', maxRows: 4 });
		const box = page.getByLabelText('Message');
		const one = (box.element() as HTMLTextAreaElement).offsetHeight;
		await userEvent.type(box, 'a{Shift>}{Enter}{/Shift}b{Shift>}{Enter}{/Shift}c');
		const three = (box.element() as HTMLTextAreaElement).offsetHeight;
		expect(three).toBeGreaterThan(one);
		await userEvent.type(
			box,
			'{Shift>}{Enter}{/Shift}d{Shift>}{Enter}{/Shift}e{Shift>}{Enter}{/Shift}f{Shift>}{Enter}{/Shift}g'
		);
		const capped = (box.element() as HTMLTextAreaElement).offsetHeight;
		expect(capped).toBeLessThan(three * 2);
	});

	it('NumberInput steps with buttons and keys and clamps', async () => {
		const onchange = vi.fn();
		await render(NumberInput, { label: 'Port', value: 45821, min: 1, max: 65535, onchange });
		await page.getByRole('button', { name: 'Increase' }).click();
		expect(onchange).toHaveBeenLastCalledWith(45822);
		const input = page.getByLabelText('Port');
		await userEvent.clear(input);
		await userEvent.type(input, '99999{Enter}');
		expect(onchange).toHaveBeenLastCalledWith(65535);
	});

	it('Avatar shows initials with a stable color', async () => {
		const { container } = await render(Avatar, { id: 'p1', name: 'Alice Smith' });
		await expect.element(page.getByText('AS')).toBeVisible();
		expect(container.querySelector('[role="img"]')?.getAttribute('aria-label')).toBe(
			'Alice Smith'
		);
	});

	it('Progress exposes value or indeterminate state', async () => {
		const { rerender } = await render(Progress, { value: 0.42, label: 'Upload' });
		const bar = page.getByRole('progressbar', { name: 'Upload' });
		await expect.element(bar).toHaveAttribute('aria-valuenow', '42');
		await rerender({ value: null, label: 'Upload' });
		await expect.element(bar).not.toHaveAttribute('aria-valuenow');
	});

	it('EmptyState and Kbd render', async () => {
		await render(EmptyState, {
			icon: 'chats',
			title: 'No messages yet',
			description: 'Say hi!'
		});
		await expect.element(page.getByRole('heading', { name: 'No messages yet' })).toBeVisible();
		await render(Kbd, { shortcut: 'Mod+K', platform: 'macos' });
		await expect.element(page.getByText('⌘K')).toBeVisible();
	});
});
