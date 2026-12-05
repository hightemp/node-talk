import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import { afterEach } from 'vitest';
// The app's tokens: real paddings and font size for layout checks.
import '#lib/theme/tokens.css';
import CameraDialog from './CameraDialog.svelte';
import { CAMERA_KEY, constraints } from './camera.ts';
import { fakeCameras } from './__fixtures__/fake-cameras.ts';

async function setup(
	labels: string[],
	stored: Record<string, string> = {},
	fail?: Error,
	size?: { width: number; height: number }
) {
	const cams = fakeCameras(labels, fail, size);
	const saved = { ...stored };
	const prefs = {
		get: (k: string) => Promise.resolve(saved[k] ?? null),
		set: (k: string, v: string) => {
			saved[k] = v;
			return Promise.resolve();
		}
	};
	const onphoto = vi.fn();
	await render(CameraDialog, { open: true, onphoto, devices: cams.devices, prefs });
	return { ...cams, onphoto, saved };
}

describe('CameraDialog (T-1402)', () => {
	afterEach(async () => {
		await page.viewport(1024, 768);
	});

	it('fits a phone screen with a portrait camera: no scrolling to the shutter', async () => {
		// Galaxy A16 WebView.
		await page.viewport(384, 750);
		await setup(['Front', 'Back'], {}, undefined, { width: 1080, height: 2336 });
		const dialog = page.getByRole('dialog', { name: 'Take a photo' });
		await expect.element(dialog.getByRole('button', { name: 'Take photo' })).toBeEnabled();
		const panel = dialog.element();
		expect(panel.scrollHeight).toBeLessThanOrEqual(panel.clientHeight + 1);
	});

	it('takes a photo, can retake, and hands over a JPEG', async () => {
		const { onphoto, calls, streams } = await setup(['Front']);
		const dialog = page.getByRole('dialog', { name: 'Take a photo' });
		await expect.element(dialog).toBeVisible();
		expect(calls[0]).toEqual(constraints(''));
		// One camera: no picker.
		expect(page.getByRole('combobox').query()).toBeNull();

		const shoot = dialog.getByRole('button', { name: 'Take photo' });
		await expect.element(shoot).toBeEnabled();
		await shoot.click();
		await expect.element(dialog.getByRole('img', { name: 'Photo you took' })).toBeVisible();
		await dialog.getByRole('button', { name: 'Retake' }).click();
		await expect.element(dialog.getByLabelText('Camera preview')).toBeInTheDocument();
		await shoot.click();
		await dialog.getByRole('button', { name: 'Use photo' }).click();

		await vi.waitFor(() => expect(onphoto).toHaveBeenCalledTimes(1));
		const file = onphoto.mock.calls[0][0] as File;
		expect(file.type).toBe('image/jpeg');
		expect(file.name).toMatch(/^photo-\d{8}-\d{6}\.jpg$/);
		expect(file.size).toBeGreaterThan(0);
		// The camera is off once the dialog closes.
		await vi.waitFor(() =>
			expect(streams.every((s) => s.getTracks().every((t) => t.readyState === 'ended'))).toBe(
				true
			)
		);
	});

	it('picks among several cameras and remembers the choice', async () => {
		const { calls, saved } = await setup(['Front', 'Back'], { [CAMERA_KEY]: 'cam1' });
		expect(calls[0]).toEqual(constraints('cam1'));
		const picker = page.getByRole('combobox', { name: 'Camera' });
		await expect.element(picker).toHaveValue('cam1');
		await picker.selectOptions('Front');
		await vi.waitFor(() => expect(saved[CAMERA_KEY]).toBe('cam0'));
		expect(calls.at(-1)).toEqual(constraints('cam0'));
	});

	it('explains a denied camera', async () => {
		await setup(['Front'], {}, Object.assign(new Error('no'), { name: 'NotAllowedError' }));
		await expect
			.element(page.getByRole('alert'))
			.toHaveTextContent(
				'Camera access is denied. Allow NodeTalk to use the camera in the system settings.'
			);
		await expect.element(page.getByRole('button', { name: 'Take photo' })).toBeDisabled();
	});
});
