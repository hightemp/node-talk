// Test cameras (T-1402).
import type { MediaDevicesLike } from '../camera.ts';

/** Cameras backed by a painted canvas: a real MediaStream, no device. */
export function fakeCameras(labels: string[], fail?: Error, size = { width: 64, height: 48 }) {
	const calls: MediaStreamConstraints[] = [];
	const streams: MediaStream[] = [];
	const devices: MediaDevicesLike = {
		enumerateDevices: () =>
			Promise.resolve(
				labels.map((label, i) => ({
					kind: 'videoinput',
					deviceId: `cam${i}`,
					label,
					groupId: '',
					toJSON: () => ({})
				}))
			),
		getUserMedia: (c?: MediaStreamConstraints) => {
			calls.push(c ?? {});
			if (fail) return Promise.reject(fail);
			const canvas = document.createElement('canvas');
			canvas.width = size.width;
			canvas.height = size.height;
			const ctx = canvas.getContext('2d')!;
			const paint = () => {
				ctx.fillStyle = `hsl(${Date.now() % 360} 80% 50%)`;
				ctx.fillRect(0, 0, size.width, size.height);
			};
			paint();
			const timer = setInterval(paint, 50);
			const s = canvas.captureStream(20);
			s.getTracks()[0].addEventListener('ended', () => clearInterval(timer));
			const stop = s.getTracks()[0].stop.bind(s.getTracks()[0]);
			s.getTracks()[0].stop = () => {
				clearInterval(timer);
				stop();
			};
			// Like a real device: the track reports the camera it opened.
			const video = c?.video;
			const exact =
				typeof video === 'object' && video.deviceId && typeof video.deviceId === 'object'
					? (video.deviceId as ConstrainDOMStringParameters).exact
					: undefined;
			const settings = s.getTracks()[0].getSettings();
			s.getTracks()[0].getSettings = () => ({
				...settings,
				deviceId: typeof exact === 'string' ? exact : 'cam0'
			});
			streams.push(s);
			return Promise.resolve(s);
		}
	};
	return { devices, calls, streams };
}
