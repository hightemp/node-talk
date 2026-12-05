<script lang="ts">
	// Take a photo for an attachment (T-1402): live preview from the chosen
	// camera, shutter, then retake or use. The photo goes to the pre-send
	// preview like a pasted file.
	import { t } from '#lib/i18n/index.ts';
	import { appSettingsApi } from '#lib/features/settings/api.ts';
	import Button from '#lib/ui/Button.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Field from '#lib/ui/Field.svelte';
	import '#lib/ui/field.css';
	import {
		CAMERA_KEY,
		cameraError,
		capture,
		constraints,
		listCameras,
		mediaDevices,
		photoName,
		stopStream,
		type CameraError,
		type CameraInfo,
		type MediaDevicesLike
	} from './camera.ts';

	interface Prefs {
		get(key: string): Promise<string | null>;
		set(key: string, value: string): Promise<void>;
	}
	interface Props {
		open?: boolean;
		onphoto: (file: File) => void;
		devices?: MediaDevicesLike;
		prefs?: Prefs;
	}

	let {
		open = $bindable(false),
		onphoto,
		devices = mediaDevices(),
		prefs = appSettingsApi()
	}: Props = $props();

	const uid = $props.id();
	let video = $state<HTMLVideoElement>();
	let stream = $state<MediaStream | null>(null);
	let cameras = $state<CameraInfo[]>([]);
	let current = $state('');
	let error = $state<CameraError | null>(null);
	let shot = $state<Blob | null>(null);
	let shotUrl = $state('');
	let busy = $state(false);
	/** The preview has a frame to take. */
	let ready = $state(false);

	const ERROR_TEXT = {
		denied: 'camera.error_denied',
		missing: 'camera.error_missing',
		busy: 'camera.error_busy',
		other: 'camera.error_other'
	} as const;

	const options = $derived(
		cameras.map((c, i) => ({
			value: c.id,
			label: c.label || t('camera.unnamed', { n: i + 1 })
		}))
	);

	async function start(id: string): Promise<void> {
		stopStream(stream);
		stream = null;
		ready = false;
		error = null;
		if (!devices?.getUserMedia) {
			error = 'missing';
			return;
		}
		try {
			let s: MediaStream;
			try {
				s = await devices.getUserMedia(constraints(id));
			} catch (e) {
				// The remembered camera is gone: take any.
				if (!id || cameraError(e) !== 'missing') throw e;
				s = await devices.getUserMedia(constraints(''));
			}
			if (!open) {
				stopStream(s);
				return;
			}
			stream = s;
			current = s.getVideoTracks()[0]?.getSettings().deviceId || id;
			// Labels are known once access is granted.
			cameras = await listCameras(devices).catch(() => []);
		} catch (e) {
			error = cameraError(e);
		}
	}

	$effect(() => {
		if (video && video.srcObject !== stream) video.srcObject = stream;
	});

	$effect(() => {
		if (!open) return;
		let cancelled = false;
		void prefs
			.get(CAMERA_KEY)
			.catch(() => null)
			.then((id) => {
				if (!cancelled) void start(id ?? '');
			});
		return () => {
			cancelled = true;
			stopStream(stream);
			stream = null;
			retake();
		};
	});

	function choose(id: string): void {
		void prefs.set(CAMERA_KEY, id).catch(() => {});
		retake();
		void start(id);
	}

	async function shoot(): Promise<void> {
		if (!video) return;
		busy = true;
		try {
			shot = await capture(video, stream?.getVideoTracks()[0]);
			shotUrl = URL.createObjectURL(shot);
		} catch {
			error = 'other';
		} finally {
			busy = false;
		}
	}

	function retake(): void {
		if (shotUrl) URL.revokeObjectURL(shotUrl);
		shot = null;
		shotUrl = '';
	}

	function use(): void {
		if (!shot) return;
		const file = new File([shot], photoName(new Date()), { type: shot.type || 'image/jpeg' });
		open = false;
		onphoto(file);
	}
</script>

<Dialog bind:open title={t('camera.title')} onclose={() => (open = false)}>
	<div class="camera">
		{#if cameras.length > 1 && !shot}
			<!-- Native select: the system picker on Android, where the custom
			     list did not open inside the dialog. -->
			<Field id="{uid}-camera" label={t('camera.choose')}>
				<select
					id="{uid}-camera"
					class="control"
					onchange={(e) => choose(e.currentTarget.value)}
				>
					{#each options as o (o.value)}
						<option value={o.value} selected={o.value === current}>{o.label}</option>
					{/each}
				</select>
			</Field>
		{/if}
		<div class="stage">
			{#if error}
				<p class="error" role="alert">{t(ERROR_TEXT[error])}</p>
			{:else if shot}
				<img src={shotUrl} alt={t('camera.photo')} />
			{:else}
				<video
					bind:this={video}
					autoplay
					playsinline
					muted
					aria-label={t('camera.preview')}
					class:hidden={!stream}
					onloadeddata={() => (ready = true)}
				></video>
				{#if !stream}<p class="note">{t('camera.starting')}</p>{/if}
			{/if}
		</div>
	</div>
	{#snippet footer()}
		{#if shot}
			<Button variant="ghost" onclick={retake}>{t('camera.retake')}</Button>
			<Button variant="primary" onclick={use}>{t('camera.use')}</Button>
		{:else}
			<Button variant="ghost" onclick={() => (open = false)}>{t('common.cancel')}</Button>
			<Button variant="primary" disabled={!ready || busy} onclick={() => void shoot()}>
				{t('camera.shoot')}
			</Button>
		{/if}
	{/snippet}
</Dialog>

<style>
	.camera {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	.stage {
		display: grid;
		place-items: center;
		min-block-size: 12rem;
		border-radius: var(--radius-md);
		background: var(--surface-2);
		overflow: hidden;
	}
	video,
	img {
		display: block;
		inline-size: 100%;
		/* What the dialog (86vh) leaves after its title, the camera picker and
		   the buttons (~15rem): the shutter stays on screen (A16: 384×750). */
		max-block-size: max(8rem, calc(86vh - 17rem));
		object-fit: contain;
		background: #000;
	}
	.hidden {
		display: none;
	}
	.note,
	.error {
		margin: 0;
		padding: var(--space-4);
		color: var(--text-muted);
		text-align: center;
	}
	.error {
		color: var(--danger);
	}
</style>
