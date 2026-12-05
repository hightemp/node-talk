import { describe, expect, it } from 'vitest';
import {
	cameraError,
	capture,
	constraints,
	hasCamera,
	listCameras,
	photoName,
	type MediaDevicesLike
} from './camera.ts';

const device = (kind: MediaDeviceKind, deviceId: string, label = '') =>
	({ kind, deviceId, label, groupId: '', toJSON: () => ({}) }) as MediaDeviceInfo;

const devices = (list: MediaDeviceInfo[]): MediaDevicesLike => ({
	enumerateDevices: () => Promise.resolve(list),
	getUserMedia: () => Promise.reject(new Error('unused'))
});

describe('camera (T-1402)', () => {
	it('lists video inputs only', async () => {
		const md = devices([
			device('audioinput', 'mic'),
			device('videoinput', 'a', 'Front'),
			device('videoinput', 'b')
		]);
		expect(await listCameras(md)).toEqual([
			{ id: 'a', label: 'Front' },
			{ id: 'b', label: '' }
		]);
		expect(await hasCamera(md)).toBe(true);
	});

	it('offers no camera without one, without the API or when listing fails', async () => {
		expect(await hasCamera(devices([device('audioinput', 'mic')]))).toBe(false);
		expect(await hasCamera(undefined)).toBe(false);
		expect(
			await hasCamera({
				enumerateDevices: () => Promise.reject(new Error('no')),
				getUserMedia: () => Promise.reject(new Error('no'))
			})
		).toBe(false);
	});

	it('maps getUserMedia errors to what the user can do', () => {
		const err = (name: string) => Object.assign(new Error(name), { name });
		expect(cameraError(err('NotAllowedError'))).toBe('denied');
		expect(cameraError(err('SecurityError'))).toBe('denied');
		expect(cameraError(err('NotFoundError'))).toBe('missing');
		expect(cameraError(err('OverconstrainedError'))).toBe('missing');
		expect(cameraError(err('NotReadableError'))).toBe('busy');
		expect(cameraError(err('TypeError'))).toBe('other');
		expect(cameraError(null)).toBe('other');
	});

	it('asks for the chosen camera or any, never the microphone', () => {
		const size = { width: { ideal: 4096 }, height: { ideal: 3072 } };
		expect(constraints('cam1')).toEqual({
			audio: false,
			video: { deviceId: { exact: 'cam1' }, ...size }
		});
		expect(constraints('')).toEqual({ audio: false, video: size });
	});

	describe('capture', () => {
		const track = {} as MediaStreamTrack;
		const video = {} as HTMLVideoElement;
		const fallback = () => Promise.resolve(new Blob(['frame'], { type: 'image/jpeg' }));

		it('takes a still at the full sensor width', async () => {
			const settings: (PhotoSettings | undefined)[] = [];
			const photo = new Blob(['photo'], { type: 'image/jpeg' });
			const blob = await capture(video, track, {
				make: () => ({
					getPhotoCapabilities: () =>
						Promise.resolve({
							imageWidth: { min: 320, max: 4000, step: 1 }
						} as PhotoCapabilities),
					takePhoto: (s?: PhotoSettings) => {
						settings.push(s);
						return Promise.resolve(photo);
					}
				}),
				fallback
			});
			expect(blob).toBe(photo);
			expect(settings).toEqual([{ imageWidth: 4000 }]);
		});

		it('falls back to the preview frame without ImageCapture or when it fails', async () => {
			expect(await (await capture(video, track, { make: undefined, fallback })).text()).toBe(
				'frame'
			);
			const blob = await capture(video, track, {
				make: () => ({
					getPhotoCapabilities: () => Promise.reject(new Error('no')),
					takePhoto: () => Promise.reject(new Error('busy'))
				}),
				fallback
			});
			expect(await blob.text()).toBe('frame');
		});
	});

	it('names photos by local time', () => {
		expect(photoName(new Date(2026, 11, 5, 14, 30, 7))).toBe('photo-20261205-143007.jpg');
	});
});
