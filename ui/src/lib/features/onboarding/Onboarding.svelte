<script lang="ts">
	// First-run wizard (T-813, FR-U7): language, name, theme, a firewall
	// hint on Windows, then a short "how it works". Each choice applies at
	// once; "Skip" keeps the defaults. Finishing stores ONBOARDED_KEY.
	import { CHANNEL_KEY, defaultChannel } from '#lib/features/updates/updates.ts';
	import { onMount, untrack } from 'svelte';
	import { LOCALES, i18n, t, type MessageKey } from '#lib/i18n/index.ts';
	import { Icon, type IconName } from '#lib/icons/index.ts';
	import type { ThemeController } from '#lib/theme/index.ts';
	import { BUILTIN_PALETTES, type ThemeMode } from '#lib/theme/theme.ts';
	import {
		Button,
		Input,
		Kbd,
		RadioGroup,
		detectPlatform,
		toasts,
		type Platform
	} from '#lib/ui/index.ts';
	import type { SettingsApi } from '#lib/features/settings/api.ts';
	import PalettePicker from '#lib/features/settings/PalettePicker.svelte';
	import LegacyImport from '#lib/features/import/LegacyImport.svelte';
	import DevicePermissions from '#lib/features/settings/DevicePermissions.svelte';
	import { wizardHasImport } from '#lib/features/import/import.ts';
	import {
		ONBOARDED_KEY,
		buildSteps,
		stepAfter,
		suggestLocale,
		type Step
	} from './onboarding.ts';

	interface Props {
		api: SettingsApi;
		theme?: ThemeController | null;
		/** `windows`, `macos`, `linux`, `android`…; detected when omitted. */
		platform?: string;
		/** System language (defaults to the browser's). */
		systemLocale?: string;
		oncomplete: () => void;
	}

	let {
		api,
		theme = null,
		platform,
		systemLocale = typeof navigator === 'undefined' ? 'en' : navigator.language,
		oncomplete
	}: Props = $props();

	let reported = $state<string>();
	const os = $derived(platform ?? reported ?? detectPlatform());
	let legacy = $state(false);
	let peerId = $state<string>();
	const steps = $derived(buildSteps({ platform: os, legacy }));
	let step = $state<Step>('language');
	const index = $derived(steps.indexOf(step));

	let language = $state(untrack(() => i18n.locale));
	let name = $state('');
	let originalName = '';
	let nameError = $state<string | undefined>();
	let busy = $state(false);
	let updateMode = $state('notify');
	let updateChannel = $state('stable');
	let heading = $state<HTMLElement>();

	const suggested = $derived(
		suggestLocale(
			systemLocale,
			LOCALES.map((l) => l.code)
		)
	);
	const suggestedName = $derived(LOCALES.find((l) => l.code === suggested)?.nativeName);

	onMount(() => {
		void Promise.all([api.appInfo(), api.get(CHANNEL_KEY).catch(() => null)])
			.then(([info, chosen]) => {
				reported = info.platform;
				// The channel the core follows until one is chosen.
				updateChannel = chosen || defaultChannel(info.version);
			})
			.catch(() => {});
		void api
			.identity()
			.then((id) => {
				peerId = id.peer_id;
				originalName = id.nick;
				if (!name) name = id.nick;
			})
			.catch(() => {});
		void api
			.legacyStatus()
			.then((s) => (legacy = wizardHasImport(s)))
			.catch(() => {});
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	// Move focus to the new step's heading for screen readers / keyboard.
	$effect(() => {
		void step;
		untrack(() => heading?.focus());
	});

	const languageOptions = $derived([
		...LOCALES.map((l) => ({ value: l.code, label: l.nativeName })),
		{ value: 'system', label: t('settings.language_system') }
	]);
	function chooseLanguage(v: string): void {
		language = v;
		void api.setLanguage(v).catch(fail);
	}

	const MODES: { value: ThemeMode; label: MessageKey }[] = [
		{ value: 'system', label: 'settings.mode_system' },
		{ value: 'light', label: 'settings.mode_light' },
		{ value: 'dark', label: 'settings.mode_dark' }
	];
	const setMode = (v: string) => void theme?.update({ mode: v as ThemeMode }).catch(fail);
	const kindPalettes = $derived(
		BUILTIN_PALETTES.filter((p) => p.kind === (theme?.dark ? 'dark' : 'light'))
	);
	const paletteValue = $derived(
		theme ? (theme.dark ? theme.settings.paletteDark : theme.settings.paletteLight) : ''
	);
	function setPalette(id: string): void {
		if (!theme) return;
		void theme.update(theme.dark ? { paletteDark: id } : { paletteLight: id }).catch(fail);
	}

	/** Leaving the name step saves it; returns false to stay. */
	async function saveName(): Promise<boolean> {
		const next = name.trim();
		if (!next) {
			nameError = t('settings.err_name_empty');
			return false;
		}
		nameError = undefined;
		if (next === originalName) return true;
		try {
			await api.setDisplayName(next);
			originalName = next;
			return true;
		} catch (e) {
			fail(e);
			return false;
		}
	}

	async function next(): Promise<void> {
		if (busy) return;
		busy = true;
		try {
			if (step === 'name' && !(await saveName())) return;
			if (step === 'done') await finish();
			else step = stepAfter(steps, step, 1);
		} finally {
			busy = false;
		}
	}

	async function finish(): Promise<void> {
		try {
			await api.set(ONBOARDED_KEY, '1');
		} catch (e) {
			// Not fatal: the wizard simply shows again next time.
			fail(e);
		}
		oncomplete();
	}

	function onNameKey(e: KeyboardEvent): void {
		if (e.key === 'Enter') void next();
	}

	const TITLES: Record<Step, MessageKey> = {
		language: 'onboarding.welcome',
		import: 'onboarding.import_title',
		name: 'onboarding.name_title',
		theme: 'onboarding.theme_title',
		updates: 'onboarding.updates_title',
		firewall: 'onboarding.firewall_title',
		android: 'onboarding.android_title',
		done: 'onboarding.done_title'
	};
	const ICONS: Record<Step, IconName> = {
		language: 'language',
		import: 'download',
		name: 'peer',
		theme: 'appearance',
		updates: 'refresh',
		firewall: 'network',
		android: 'notifications',
		done: 'success'
	};
	const TIPS: { icon: IconName; text: MessageKey }[] = [
		{ icon: 'network', text: 'onboarding.tip_discovery' },
		{ icon: 'trusted', text: 'onboarding.tip_trust' },
		{ icon: 'add-peer', text: 'onboarding.tip_add' }
	];
	const kbdPlatform = $derived(os as Platform);
</script>

<div class="onboarding">
	<div class="card" role="dialog" aria-modal="false" aria-labelledby="onboarding-title">
		<ol
			class="dots"
			aria-label={t('onboarding.progress', { current: index + 1, total: steps.length })}
		>
			{#each steps as s, i (s)}
				<li class:on={i <= index} aria-current={s === step ? 'step' : undefined}>
					<span class="sr-only">{t(TITLES[s])}</span>
				</li>
			{/each}
		</ol>
		<div class="icon"><Icon name={ICONS[step]} size="lg" /></div>
		<h1 id="onboarding-title" tabindex="-1" bind:this={heading}>{t(TITLES[step])}</h1>

		{#if step === 'language'}
			<p class="lead">{t('onboarding.welcome_lead')}</p>
			<RadioGroup
				label={t('settings.language')}
				options={languageOptions}
				value={language}
				onchange={chooseLanguage}
			/>
			{#if suggested && suggestedName && language !== suggested}
				<p class="hint">
					<span>{t('onboarding.language_suggest', { language: suggestedName })}</span>
					<Button size="sm" variant="ghost" onclick={() => chooseLanguage(suggested)}>
						{suggestedName}
					</Button>
				</p>
			{/if}
		{:else if step === 'import'}
			<p class="lead">{t('onboarding.import_lead')}</p>
			<LegacyImport
				{api}
				{peerId}
				wizard
				onimported={() =>
					void api
						.identity()
						.then((id) => {
							originalName = id.nick;
							name = id.nick;
						})
						.catch(() => {})}
			/>
		{:else if step === 'name'}
			<p class="lead">{t('onboarding.name_lead')}</p>
			<Input
				label={t('settings.display_name')}
				bind:value={name}
				error={nameError}
				maxlength={64}
				autocomplete="off"
				onkeydown={onNameKey}
			/>
		{:else if step === 'theme'}
			{#if theme}
				<RadioGroup
					label={t('settings.theme_mode')}
					orientation="horizontal"
					options={MODES.map((m) => ({ value: m.value, label: t(m.label) }))}
					value={theme.settings.mode}
					onchange={setMode}
				/>
				<PalettePicker
					label={t(theme.dark ? 'settings.palette_dark' : 'settings.palette_light')}
					palettes={kindPalettes}
					value={paletteValue}
					accent={theme.settings.accent}
					onchange={setPalette}
				/>
			{/if}
			<p class="hint">{t('onboarding.theme_later')}</p>
		{:else if step === 'updates'}
			<p class="lead">{t('onboarding.updates_lead')}</p>
			<RadioGroup
				label={t('updates.mode')}
				options={[
					{ value: 'notify', label: t('updates.mode_notify') },
					{ value: 'auto', label: t('updates.mode_auto') },
					{ value: 'off', label: t('updates.mode_off') }
				]}
				value={updateMode}
				onchange={(v: string) => {
					updateMode = v;
					void api.set('update.mode', v).catch(fail);
				}}
			/>
			<RadioGroup
				label={t('updates.channel')}
				orientation="horizontal"
				options={[
					{ value: 'stable', label: t('updates.channel_stable') },
					{ value: 'beta', label: t('updates.channel_beta') }
				]}
				value={updateChannel}
				onchange={(v: string) => {
					updateChannel = v;
					void api.set('update.channel', v).catch(fail);
				}}
			/>
			<p class="hint">{t('onboarding.updates_later')}</p>
		{:else if step === 'android'}
			<p class="lead">{t('onboarding.android_lead')}</p>
			<DevicePermissions {api} />
		{:else if step === 'firewall'}
			<p class="lead">{t('onboarding.firewall_lead')}</p>
			<p class="hint">{t('onboarding.firewall_hint')}</p>
		{:else}
			<ul class="tips">
				{#each TIPS as tip (tip.text)}
					<li>
						<Icon name={tip.icon} />
						<span>
							{t(tip.text)}
							{#if tip.text === 'onboarding.tip_add'}<Kbd
									shortcut="Mod+N"
									platform={kbdPlatform}
								/>{/if}
						</span>
					</li>
				{/each}
			</ul>
		{/if}

		<footer>
			{#if step !== 'done'}
				<Button variant="ghost" onclick={() => void finish()}>
					{t('onboarding.skip')}
				</Button>
			{/if}
			<span class="spacer"></span>
			{#if index > 0}
				<Button onclick={() => (step = stepAfter(steps, step, -1))}>
					{t('onboarding.back')}
				</Button>
			{/if}
			<Button variant="primary" loading={busy} onclick={() => void next()}>
				{step === 'done' ? t('onboarding.start') : t('onboarding.next')}
			</Button>
		</footer>
	</div>
</div>

<style>
	.onboarding {
		display: grid;
		place-items: center;
		min-block-size: 100%;
		padding: var(--space-4);
		background: var(--bg);
		overflow-y: auto;
	}
	.card {
		display: grid;
		gap: var(--space-4);
		inline-size: min(560px, 100%);
		padding: var(--space-6);
		border: 1px solid var(--border);
		border-radius: var(--radius-xl);
		background: var(--surface-1);
		box-shadow: 0 24px 64px var(--shadow);
	}
	.dots {
		display: flex;
		gap: var(--space-1);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.dots li {
		flex: 1;
		block-size: 4px;
		border-radius: var(--radius-full);
		background: var(--surface-3);
	}
	.dots li.on {
		background: var(--accent);
	}
	.icon {
		display: grid;
		place-items: center;
		inline-size: 48px;
		block-size: 48px;
		border-radius: var(--radius-full);
		background: var(--accent-soft);
		color: var(--accent);
	}
	h1 {
		margin: 0;
		font-size: var(--text-xl);
		outline: none;
	}
	.lead {
		margin: 0;
		color: var(--text);
	}
	.hint {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.tips {
		display: grid;
		gap: var(--space-3);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.tips li {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
	}
	.tips li :global(svg) {
		flex: none;
		color: var(--accent);
	}
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
		padding-block-start: var(--space-2);
	}
	.spacer {
		flex: 1;
	}
</style>
