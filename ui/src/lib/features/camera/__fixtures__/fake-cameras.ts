// Test cameras (T-1402).
import type { MediaDevicesLike } from '../camera.ts';

/** Cameras backed by a painted canvas: a real MediaStream, no device. */
export function fakeCameras(labels: string[], fail?: Error) {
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
			canvas.width = 64;
			canvas.height = 48;
			const ctx = canvas.getContext('2d')!;
			const paint = () => {
				ctx.fillStyle = `hsl(${Date.now() % 360} 80% 50%)`;
				ctx.fillRect(0, 0, 64, 48);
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
			streams.push(s);
			return Promise.resolve(s);
		}
	};
	return { devices, calls, streams };
}
