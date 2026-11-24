import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { makePeer } from '#lib/ipc/mock.ts';
import DropZone from './DropZone.svelte';
import { dropTarget } from './drop.ts';

function drag(type: string, files: File[] = [new File(['x'], 'a.txt')]): DragEvent {
	const dt = new DataTransfer();
	for (const f of files) dt.items.add(f);
	const e = new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: dt });
	window.dispatchEvent(e);
	return e;
}

describe('dropTarget', () => {
	it('needs an open chat with a trusted peer', () => {
		expect(dropTarget(undefined)).toEqual({ kind: 'none' });
		expect(dropTarget(makePeer({ id: 'a', nickname: 'al', trust: 'unknown' }))).toEqual({
			kind: 'locked',
			name: 'al'
		});
		expect(
			dropTarget(makePeer({ id: 'a', nickname: 'al', display_name: 'Al', trust: 'trusted' }))
		).toEqual({ kind: 'ok', name: 'Al' });
	});
});

describe('DropZone', () => {
	it('covers the window while files are dragged and hands them over', async () => {
		const ondrop = vi.fn();
		await render(DropZone, { peer: makePeer({ id: 'a', nickname: 'alice' }), ondrop });
		expect(page.getByText('Drop files to send to alice').query()).toBeNull();
		expect(drag('dragenter').defaultPrevented).toBe(true);
		await expect.element(page.getByText('Drop files to send to alice')).toBeVisible();
		drag('dragover');
		// Leaving a child keeps it; leaving the window hides it.
		drag('dragenter');
		drag('dragleave');
		await expect.element(page.getByText('Drop files to send to alice')).toBeVisible();
		drag('dragleave');
		await expect.element(page.getByText('Drop files to send to alice')).not.toBeInTheDocument();
		drag('dragenter');
		const file = new File(['hello'], 'notes.txt');
		expect(drag('drop', [file]).defaultPrevented).toBe(true);
		expect(ondrop).toHaveBeenCalledWith({ files: [file] });
		expect(page.getByText('Drop files to send to alice').query()).toBeNull();
	});

	it('explains why a drop cannot be sent', async () => {
		const ondrop = vi.fn();
		await render(DropZone, { peer: undefined, ondrop });
		drag('dragenter');
		await expect.element(page.getByText('Open a chat to send files')).toBeVisible();
		drag('drop');
		expect(ondrop).not.toHaveBeenCalled();
	});

	it('ignores drags without files (text, links)', async () => {
		const ondrop = vi.fn();
		await render(DropZone, { peer: makePeer({ id: 'a', nickname: 'alice' }), ondrop });
		const dt = new DataTransfer();
		dt.setData('text/plain', 'hi');
		window.dispatchEvent(new DragEvent('dragenter', { bubbles: true, dataTransfer: dt }));
		await new Promise((r) => setTimeout(r, 50));
		expect(page.getByText('Drop files to send to alice').query()).toBeNull();
	});
});
