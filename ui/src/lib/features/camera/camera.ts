// Photo from a camera for attachments (T-1402, FR-F13): getUserMedia in
// the WebView. The shell grants the camera to the WebView (and turns on
// WebKitGTK's media stream); the OS asks the user.

/** Setting: the camera picked last (`deviceId`). */
export const CAMERA_KEY = 'ui.camera';

export type MediaDevicesLike = Pick<MediaDevices, 'getUserMedia' | 'enumerateDevices'>;

export interface CameraInfo {
	id: string;
	/** Empty until the camera permission is granted. */
	label: string;
}

export type CameraError = 'denied' | 'missing' | 'busy' | 'other';

export function mediaDevices(): MediaDevicesLike | undefined {
	return typeof navigator === 'undefined' ? undefined : navigator.mediaDevices;
}

export async function listCameras(md: MediaDevicesLike | undefined): Promise<CameraInfo[]> {
	if (!md?.enumerateDevices) return [];
	const all = await md.enumerateDevices();
	return all
		.filter((d) => d.kind === 'videoinput')
		.map((d) => ({ id: d.deviceId, label: d.label }));
}

/** Whether a camera can be offered (any video input, permission or not). */
export async function hasCamera(md: MediaDevicesLike | undefined): Promise<boolean> {
	if (!md?.getUserMedia) return false;
	try {
		return (await listCameras(md)).length > 0;
	} catch {
		return false;
	}
}

export function cameraError(e: unknown): CameraError {
	const name = (e as { name?: string } | null)?.name;
	switch (name) {
		case 'NotAllowedError':
		case 'SecurityError':
			return 'denied';
		case 'NotFoundError':
		case 'OverconstrainedError':
			return 'missing';
		case 'NotReadableError':
		case 'AbortError':
			return 'busy';
		default:
			return 'other';
	}
}

const pad = (n: number) => String(n).padStart(2, '0');

/** `photo-20261205-143007.jpg` in local time. */
export function photoName(d: Date): string {
	const day = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}`;
	const time = `${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
	return `photo-${day}-${time}.jpg`;
}

/** Video constraints for `id` (any camera when empty). Without a size the
 *  browser opens 640×480; ask for the largest mode the camera has. */
export function constraints(id: string): MediaStreamConstraints {
	const size = { width: { ideal: 4096 }, height: { ideal: 3072 } };
	return { audio: false, video: id ? { deviceId: { exact: id }, ...size } : size };
}

export type StillCamera = Pick<ImageCapture, 'getPhotoCapabilities' | 'takePhoto'>;

export interface CaptureOptions {
	/** ImageCapture where the WebView has it (Android); none in WebKitGTK. */
	make?: (track: MediaStreamTrack) => StillCamera;
	fallback?: (video: HTMLVideoElement) => Promise<Blob>;
}

const imageCapture =
	typeof ImageCapture === 'undefined' ? undefined : (t: MediaStreamTrack) => new ImageCapture(t);

/** A photo at the camera's full resolution (a still from the sensor, like the
 *  camera app), else the current preview frame. */
export async function capture(
	video: HTMLVideoElement,
	track: MediaStreamTrack | undefined,
	{ make = imageCapture, fallback = snapshot }: CaptureOptions = {}
): Promise<Blob> {
	if (track && make) {
		try {
			const still = make(track);
			const caps = await still.getPhotoCapabilities().catch(() => null);
			const width = caps?.imageWidth?.max;
			const photo = await still.takePhoto(width ? { imageWidth: width } : undefined);
			if (photo.size > 0) return photo;
		} catch {
			// The preview frame below.
		}
	}
	return fallback(video);
}

/** The current frame of `video` as a JPEG. */
export function snapshot(video: HTMLVideoElement, quality = 0.9): Promise<Blob> {
	const canvas = document.createElement('canvas');
	canvas.width = video.videoWidth;
	canvas.height = video.videoHeight;
	const ctx = canvas.getContext('2d');
	if (!ctx || !canvas.width) return Promise.reject(new Error('no frame'));
	ctx.drawImage(video, 0, 0);
	return new Promise((resolve, reject) =>
		canvas.toBlob(
			(b) => (b ? resolve(b) : reject(new Error('no frame'))),
			'image/jpeg',
			quality
		)
	);
}

export function stopStream(stream: MediaStream | null | undefined): void {
	for (const track of stream?.getTracks() ?? []) track.stop();
}
