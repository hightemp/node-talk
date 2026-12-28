<script lang="ts">
	// Settings screen (T-812, PRD §5.8): sections with a search over every
	// row. Every change applies and saves at once; there is no Save button.
	import { onMount, tick, untrack } from 'svelte';
	import { LOCALES, t, type MessageKey } from '#lib/i18n/index.ts';
	import { Icon } from '#lib/icons/index.ts';
	import type { AppInfo, IdentityInfo, TitlebarInfo, TitlebarMode } from '#lib/ipc/bindings.ts';
	import type { PeerView, Trust } from '#lib/ipc/backend.ts';
	import type { Stores } from '#lib/stores/index.svelte.ts';
	import type { ThemeController } from '#lib/theme/index.ts';
	import { BUILTIN_PALETTES, type Density, type ThemeMode } from '#lib/theme/theme.ts';
	import { copyText } from '#lib/shell/clipboard.ts';
	import {
		Avatar,
		Button,
		IconButton,
		Input,
		NumberInput,
		RadioGroup,
		Select,
		Slider,
		Switch,
		detectPlatform,
		toasts
	} from '#lib/ui/index.ts';
	import type { FilePickers } from '#lib/features/transfers/actions.ts';
	import { safetyRows } from '#lib/features/peers/peers.ts';
	import type { SettingsApi } from './api.ts';
	import { SettingsStore, type SettingKey } from './store.svelte.ts';
	import { searchRows, visibleSections, type SectionId } from './schema.ts';
	import PalettePicker from './PalettePicker.svelte';
	import NetworkSettings from './NetworkSettings.svelte';
	import LegacyImport from '#lib/features/import/LegacyImport.svelte';
	import DevicePermissions from './DevicePermissions.svelte';
	import UpdateSettings from '#lib/features/updates/UpdateSettings.svelte';
	import type { UpdatesStore } from '#lib/features/updates/store.svelte.ts';
	import NetworkDiagnostics from '#lib/features/health/NetworkDiagnostics.svelte';
	import SharingSettings from '#lib/features/sharing/SharingSettings.svelte';
	import type { StorageAccess } from '#lib/features/files/storage.ts';
	import type { SharesApi } from '#lib/features/sharing/api.ts';

	interface Props {
		api: SettingsApi;
		stores: Stores;
		/** The live theme; the appearance rows need it. */
		theme?: ThemeController | null;
		pickFolder?: FilePickers['pickFolder'];
		pickDatabase?: FilePickers['pickDatabase'];
		dnd?: boolean;
		/** DND lives in the shell too (titlebar bell, tray). */
		ondnd?: (on: boolean) => void;
		ontitlebar?: (info: TitlebarInfo) => void;
		/** Overrides the platform check (tests). */
		desktop?: boolean;
		/** Section to scroll to when the screen opens. */
		section?: string | null;
		/** Settings → Updates (T-1210); hidden without it. */
		updates?: UpdatesStore | null;
		pickUpdatePackage?: FilePickers['pickUpdatePackage'];
		/** Settings → Sharing (T-1505); hidden without it. */
		sharesApi?: SharesApi | null;
		/** Android: access to shared storage by path (T-1507). */
		storage?: StorageAccess;
	}

	let {
		api,
		stores,
		theme = null,
		pickFolder,
		pickDatabase,
		dnd = false,
		ondnd,
		ontitlebar,
		desktop,
		section = null,
		updates = null,
		pickUpdatePackage,
		sharesApi = null,
		storage
	}: Props = $props();

	const store = untrack(() => new SettingsStore(api));

	let identity = $state<IdentityInfo | null>(null);
	let info = $state<AppInfo | null>(null);
	let autostart = $state(false);
	let name = $state('');
	let nameError = $state<string | undefined>();
	let query = $state('');
	let active = $state<SectionId>('profile');
	let content = $state<HTMLElement>();

	const platform = $derived(info?.platform ?? detectPlatform());
	const isDesktop = $derived(desktop ?? !['android', 'ios'].includes(platform));
	const sections = $derived(visibleSections(isDesktop));
	const hits = $derived(searchRows(query, sections));
	const show = (id: string) => !hits || hits.has(id);
	const ROWS_OF: Record<SectionId, string[]> = {
		profile: ['display_name', 'peer_id', 'safety_code'],
		appearance: [
			'theme_mode',
			'palettes',
			'accent',
			'density',
			'scale',
			'message_style',
			'titlebar'
		],
		chat: ['send_key', 'read_receipts', 'markdown', 'queue_ttl'],
		files: ['downloads_dir', 'thumbs', 'auto_accept', 'parallel', 'chunk_size'],
		sharing: ['sharing_enabled', 'shares'],
		notifications: ['notify_enabled', 'notify_preview', 'dnd', 'notify_focused'],
		system: ['autostart', 'start_in_tray', 'minimize_to_tray', 'close_to_tray'],
		network: [
			'discovery_port',
			'multicast_port',
			'multicast_group',
			'tcp_port',
			'peer_timeout'
		],
		peers: ['trusted', 'blocked', 'v1_upgrade', 'v1_compat', 'reject_downgrade'],
		language: ['language'],
		data: ['legacy_import'],
		updates: ['update_mode', 'update_channel', 'update_check'],
		about: ['version']
	};
	// Android permissions (T-1102) exist only there.
	const rowsOf = (id: SectionId): string[] =>
		id === 'notifications' && platform === 'android'
			? ['device_permissions', 'foreground_service', ...ROWS_OF[id]]
			: ROWS_OF[id];
	const shownSections = $derived(
		sections.filter(
			(s) =>
				(s.id !== 'updates' || updates) &&
				(s.id !== 'sharing' || sharesApi) &&
				rowsOf(s.id).some(show)
		)
	);

	onMount(() => {
		const start = untrack(() => section);
		void store
			.load()
			.catch(() => {})
			.then(async () => {
				if (!start || !sections.some((s) => s.id === start)) return;
				await tick();
				jump(start as SectionId);
			});
		void stores.health.load();
		void api
			.identity()
			.then((id) => {
				identity = id;
				name = id.nick;
			})
			.catch(() => {});
		void api
			.appInfo()
			.then((i) => (info = i))
			.catch(() => {});
		void api
			.autostart()
			.then((on) => (autostart = on))
			.catch(() => {});
	});

	const fail = (e: unknown) =>
		toasts.push({ message: String((e as Error)?.message ?? e), kind: 'error' });

	const save = (key: SettingKey, value: string) => void store.save(key, value).catch(fail);
	const flag = (key: SettingKey) => (on: boolean) => save(key, on ? '1' : '0');

	// ------------------------------------------------------------ profile

	async function commitName(): Promise<void> {
		const next = name.trim();
		if (!next) {
			nameError = t('settings.err_name_empty');
			return;
		}
		nameError = undefined;
		if (!identity || next === identity.nick) return;
		try {
			await api.setDisplayName(next);
			identity = { ...identity, nick: next };
			name = next;
		} catch (e) {
			fail(e);
		}
	}
	function onNameKey(e: KeyboardEvent): void {
		if (e.key === 'Enter') void commitName();
	}

	// --------------------------------------------------------- appearance

	const MODES: { value: ThemeMode; label: MessageKey }[] = [
		{ value: 'system', label: 'settings.mode_system' },
		{ value: 'light', label: 'settings.mode_light' },
		{ value: 'dark', label: 'settings.mode_dark' }
	];
	const DENSITIES: { value: Density; label: MessageKey }[] = [
		{ value: 'compact', label: 'settings.density_compact' },
		{ value: 'cozy', label: 'settings.density_cozy' },
		{ value: 'comfortable', label: 'settings.density_comfortable' }
	];
	const TITLEBARS: { value: TitlebarMode; label: MessageKey }[] = [
		{ value: 'auto', label: 'settings.titlebar_auto' },
		{ value: 'custom', label: 'settings.titlebar_custom' },
		{ value: 'system', label: 'settings.titlebar_system' }
	];
	const palettes = $derived([...BUILTIN_PALETTES, ...(theme?.userPalettes ?? [])]);
	const lightPalettes = $derived(palettes.filter((p) => p.kind === 'light'));
	const darkPalettes = $derived(palettes.filter((p) => p.kind === 'dark'));

	const updateTheme = (patch: Parameters<ThemeController['update']>[0]) =>
		void theme?.update(patch).catch(fail);
	const setMode = (v: string) => updateTheme({ mode: v as ThemeMode });
	const setDensity = (v: string) => updateTheme({ density: v as Density });
	const setScale = (v: number) => updateTheme({ scale: v });
	const setLight = (id: string) => updateTheme({ paletteLight: id });
	const setDark = (id: string) => updateTheme({ paletteDark: id });
	const setAccent = (e: Event) =>
		updateTheme({ accent: (e.currentTarget as HTMLInputElement).value });
	const percent = (v: number) => `${v}%`;
	const setStyle = (v: string) => save('chat.message_style', v);

	async function setTitlebar(mode: string): Promise<void> {
		try {
			const next = await api.setTitlebar(mode as TitlebarMode);
			store.remember('ui.titlebar', next.mode);
			ontitlebar?.(next);
		} catch (e) {
			fail(e);
		}
	}
	const onTitlebar = (v: string) => void setTitlebar(v);

	// --------------------------------------------------------------- chat

	const TTLS = [
		{ value: '0', label: 'settings.ttl_forever' },
		{ value: '3600', label: 'settings.ttl_hour' },
		{ value: '86400', label: 'settings.ttl_day' },
		{ value: '604800', label: 'settings.ttl_week' }
	] as const;
	const ttlOptions = $derived.by(() => {
		const opts: { value: string; label: string }[] = TTLS.map((o) => ({
			value: o.value,
			label: t(o.label)
		}));
		const current = store.get('chat.queue_ttl_secs');
		if (!opts.some((o) => o.value === current))
			opts.push({ value: current, label: `${current} s` });
		return opts;
	});
	const setSendKey = (v: string) => save('chat.send_key', v);
	const setV1Upgrade = (v: string) => save('trust.v1_upgrade', v);
	const setTtl = (v: string) => save('chat.queue_ttl_secs', v);

	// -------------------------------------------------------------- files

	async function setDownloads(dir: string): Promise<void> {
		try {
			await store.save('downloads_dir', dir);
		} catch (e) {
			fail(e);
		}
		await stores.health.load();
	}
	async function changeDownloads(): Promise<void> {
		const dir = await pickFolder?.();
		if (dir) await setDownloads(dir);
	}
	const setMaxMb = (v: number) => save('files.auto_accept_max_mb', String(v));
	const setParallel = (v: number) => save('net.max_parallel_transfers', String(v));
	const CHUNKS = [
		{ value: '65536', label: '64 KiB' },
		{ value: '262144', label: '256 KiB' },
		{ value: '524288', label: '512 KiB' },
		{ value: '1048576', label: '1 MiB' }
	];
	const setChunk = (v: string) => save('net.chunk_size', v);

	// ------------------------------------------------------ notifications

	/** The service starts or stops at once, not just on the next launch. */
	function setForegroundService(on: boolean): void {
		store.remember('android.foreground_service', on ? '1' : '0');
		void api.setForegroundService(on).catch(fail);
	}

	function setDnd(on: boolean): void {
		store.remember('notifications.dnd', on ? '1' : '0');
		if (ondnd) ondnd(on);
		else void api.setDnd(on).catch(fail);
	}

	// ------------------------------------------------------------- system

	async function setAutostart(on: boolean): Promise<void> {
		autostart = on;
		try {
			await api.setAutostart(on);
		} catch (e) {
			autostart = !on;
			fail(e);
		}
	}
	const onAutostart = (on: boolean) => void setAutostart(on);

	// -------------------------------------------------------------- peers

	const shown = (p: PeerView) => p.display_name || p.nickname;
	const trusted = $derived(stores.peers.sorted.filter((p) => p.trust === 'trusted'));
	const blocked = $derived(stores.peers.sorted.filter((p) => p.trust === 'blocked'));
	const setTrust = (p: PeerView, trust: Trust) =>
		void stores.peers.setTrust(p.id, trust).catch(fail);

	// ----------------------------------------------------------- language

	const languageOptions = $derived([
		{ value: 'system', label: t('settings.language_system') },
		...LOCALES.map((l) => ({ value: l.code, label: l.nativeName }))
	]);
	async function setLanguage(pref: string): Promise<void> {
		try {
			await api.setLanguage(pref);
			store.remember('i18n.language', pref);
		} catch (e) {
			fail(e);
		}
	}
	const onLanguage = (v: string) => void setLanguage(v);

	// ------------------------------------------------------------- layout

	function jump(id: SectionId): void {
		active = id;
		content?.querySelector(`#settings-${id}`)?.scrollIntoView({ block: 'start' });
	}
</script>

<section class="settings" aria-labelledby="settings-title">
	<header>
		<h1 id="settings-title">{t('settings.title')}</h1>
		<div class="search">
			<Input
				type="search"
				label={t('settings.search')}
				hideLabel
				placeholder={t('settings.search')}
				bind:value={query}
				autocomplete="off"
			/>
		</div>
	</header>
	<div class="body">
		<nav aria-label={t('settings.sections')}>
			{#each shownSections as s (s.id)}
				<button
					type="button"
					class:active={active === s.id && !hits}
					aria-current={active === s.id && !hits ? 'true' : undefined}
					onclick={() => jump(s.id)}
				>
					<Icon name={s.icon} size="sm" />
					{t(s.title)}
				</button>
			{/each}
		</nav>
		<div class="content" bind:this={content}>
			{#if !shownSections.length}
				<p class="nomatch">{t('settings.no_match', { query: query.trim() })}</p>
			{/if}
			{#each shownSections as s (s.id)}
				<section class="group" id="settings-{s.id}" aria-labelledby="settings-h-{s.id}">
					<h2 id="settings-h-{s.id}">{t(s.title)}</h2>
					<div class="rows">
						{#if s.id === 'profile'}
							{#if show('display_name')}
								<div class="row" data-row="display_name">
									<Input
										label={t('settings.display_name')}
										hint={t('settings.display_name_hint')}
										error={nameError}
										bind:value={name}
										maxlength={64}
										onblur={() => void commitName()}
										onkeydown={onNameKey}
									/>
								</div>
							{/if}
							{#if show('peer_id') && identity}
								<div class="row inline" data-row="peer_id">
									<span class="label">{t('settings.peer_id')}</span>
									<code class="mono">{identity.peer_id}</code>
									<IconButton
										icon="copy"
										size="sm"
										label={t('settings.copy')}
										onclick={() =>
											void copyText(identity?.peer_id ?? '', { toast: true })}
									/>
								</div>
							{/if}
							{#if show('safety_code') && identity}
								<div class="row inline" data-row="safety_code">
									<span class="label">{t('settings.safety_code')}</span>
									<code class="mono code">
										{#each safetyRows(identity.safety_code) as r, i (i)}<span>
												{r}
											</span>{/each}
									</code>
									<IconButton
										icon="copy"
										size="sm"
										label={t('settings.copy')}
										onclick={() =>
											void copyText(identity?.safety_code ?? '', {
												toast: true
											})}
									/>
									<p class="hint wide">{t('settings.safety_code_hint')}</p>
								</div>
							{/if}
						{:else if s.id === 'appearance'}
							{#if theme}
								{#if show('theme_mode')}
									<div class="row" data-row="theme_mode">
										<RadioGroup
											label={t('settings.theme_mode')}
											orientation="horizontal"
											options={MODES.map((m) => ({
												value: m.value,
												label: t(m.label)
											}))}
											value={theme.settings.mode}
											onchange={setMode}
										/>
									</div>
								{/if}
								{#if show('palettes')}
									<div class="row" data-row="palettes">
										<PalettePicker
											label={t('settings.palette_light')}
											palettes={lightPalettes}
											value={theme.settings.paletteLight}
											accent={theme.settings.accent}
											onchange={setLight}
										/>
										<PalettePicker
											label={t('settings.palette_dark')}
											palettes={darkPalettes}
											value={theme.settings.paletteDark}
											accent={theme.settings.accent}
											onchange={setDark}
										/>
									</div>
								{/if}
								{#if show('accent')}
									<div class="row inline" data-row="accent">
										<label class="label" for="settings-accent">
											{t('settings.accent')}
										</label>
										<input
											id="settings-accent"
											type="color"
											value={theme.settings.accent ??
												theme.palette.colors.accent}
											onchange={setAccent}
										/>
										<span class="hint">
											{theme.settings.accent ?? t('settings.accent_default')}
										</span>
										{#if theme.settings.accent}
											<Button
												size="sm"
												variant="ghost"
												onclick={() => updateTheme({ accent: null })}
											>
												{t('settings.accent_reset')}
											</Button>
										{/if}
									</div>
								{/if}
								{#if show('density')}
									<div class="row" data-row="density">
										<RadioGroup
											label={t('settings.density')}
											orientation="horizontal"
											options={DENSITIES.map((d) => ({
												value: d.value,
												label: t(d.label)
											}))}
											value={theme.settings.density}
											onchange={setDensity}
										/>
									</div>
								{/if}
								{#if show('scale')}
									<div class="row" data-row="scale">
										<Slider
											label={t('settings.scale')}
											min={80}
											max={150}
											step={10}
											value={theme.settings.scale}
											format={percent}
											onchange={setScale}
										/>
									</div>
								{/if}
							{/if}
							{#if show('message_style')}
								<div class="row" data-row="message_style">
									<RadioGroup
										label={t('settings.message_style')}
										orientation="horizontal"
										options={[
											{
												value: 'bubbles',
												label: t('settings.style_bubbles')
											},
											{ value: 'list', label: t('settings.style_list') }
										]}
										value={store.get('chat.message_style')}
										onchange={setStyle}
									/>
								</div>
							{/if}
							{#if show('titlebar') && isDesktop}
								<div class="row narrow" data-row="titlebar">
									<Select
										label={t('settings.titlebar')}
										options={TITLEBARS.map((o) => ({
											value: o.value,
											label: t(o.label)
										}))}
										value={store.get('ui.titlebar')}
										onchange={onTitlebar}
									/>
								</div>
							{/if}
						{:else if s.id === 'chat'}
							{#if show('send_key')}
								<div class="row" data-row="send_key">
									<RadioGroup
										label={t('settings.send_key')}
										options={[
											{ value: 'enter', label: t('settings.send_enter') },
											{
												value: 'mod_enter',
												label: t('settings.send_mod_enter')
											}
										]}
										value={store.get('chat.send_key')}
										onchange={setSendKey}
									/>
								</div>
							{/if}
							{#if show('read_receipts')}
								<div class="row" data-row="read_receipts">
									<Switch
										label={t('settings.read_receipts')}
										description={t('settings.read_receipts_hint')}
										checked={store.flag('chat.read_receipts')}
										onchange={flag('chat.read_receipts')}
									/>
								</div>
							{/if}
							{#if show('markdown')}
								<div class="row" data-row="markdown">
									<Switch
										label={t('settings.markdown')}
										description={t('settings.markdown_hint')}
										checked={store.flag('chat.markdown')}
										onchange={flag('chat.markdown')}
									/>
								</div>
							{/if}
							{#if show('queue_ttl')}
								<div class="row narrow" data-row="queue_ttl">
									<Select
										label={t('settings.queue_ttl')}
										options={ttlOptions}
										value={store.get('chat.queue_ttl_secs')}
										onchange={setTtl}
									/>
								</div>
							{/if}
						{:else if s.id === 'files'}
							{#if show('downloads_dir')}
								<div class="row inline" data-row="downloads_dir">
									<span class="label">{t('settings.downloads_dir')}</span>
									<span class="path" title={store.get('downloads_dir')}>
										{store.get('downloads_dir') ||
											t('settings.downloads_default')}
									</span>
									{#if pickFolder}
										<Button
											size="sm"
											icon="folder-open"
											onclick={() => void changeDownloads()}
										>
											{t('settings.change')}
										</Button>
									{/if}
									{#if store.get('downloads_dir')}
										<Button
											size="sm"
											variant="ghost"
											onclick={() => void setDownloads('')}
										>
											{t('settings.reset')}
										</Button>
									{/if}
									{#if stores.health.downloadsBlocked}
										<p class="error wide" role="alert">
											{t('health.downloads_hint', {
												dir: stores.health.status?.downloads_dir ?? ''
											})}
										</p>
									{/if}
								</div>
							{/if}
							{#if show('thumbs')}
								<div class="row" data-row="thumbs">
									<Switch
										label={t('settings.files_thumbs')}
										description={t('settings.files_thumbs_hint')}
										checked={store.flag('files.thumbs')}
										onchange={flag('files.thumbs')}
									/>
								</div>
							{/if}
							{#if show('auto_accept')}
								<div class="row" data-row="auto_accept">
									<Switch
										label={t('settings.auto_accept')}
										checked={store.flag('files.auto_accept')}
										onchange={flag('files.auto_accept')}
									/>
									<div class="narrow">
										<NumberInput
											label={t('settings.auto_accept_max')}
											min={1}
											max={1000000}
											value={Number(store.get('files.auto_accept_max_mb'))}
											disabled={!store.flag('files.auto_accept')}
											onchange={setMaxMb}
										/>
									</div>
								</div>
							{/if}
							{#if show('parallel')}
								<div class="row narrow" data-row="parallel">
									<NumberInput
										label={t('settings.parallel')}
										min={1}
										max={10}
										value={Number(store.get('net.max_parallel_transfers'))}
										onchange={setParallel}
									/>
								</div>
							{/if}
							{#if show('chunk_size')}
								<div class="row narrow" data-row="chunk_size">
									<Select
										label={t('settings.chunk_size')}
										options={CHUNKS.map((c) => ({
											value: c.value,
											label: c.label
										}))}
										value={store.get('net.chunk_size')}
										onchange={setChunk}
									/>
									<p class="hint">{t('settings.chunk_size_hint')}</p>
								</div>
							{/if}
						{:else if s.id === 'notifications'}
							{#if platform === 'android' && show('device_permissions')}
								<div class="row" data-row="device_permissions">
									<h3>{t('settings.device_permissions')}</h3>
									<DevicePermissions {api} />
								</div>
							{/if}
							{#if platform === 'android' && show('foreground_service')}
								<div class="row" data-row="foreground_service">
									<Switch
										label={t('settings.foreground_service')}
										description={t('settings.foreground_service_hint')}
										checked={store.flag('android.foreground_service')}
										onchange={setForegroundService}
									/>
								</div>
							{/if}
							{#if show('notify_enabled')}
								<div class="row" data-row="notify_enabled">
									<Switch
										label={t('settings.notify_enabled')}
										checked={store.flag('notifications.enabled')}
										onchange={flag('notifications.enabled')}
									/>
								</div>
							{/if}
							{#if show('notify_preview')}
								<div class="row" data-row="notify_preview">
									<Switch
										label={t('settings.notify_preview')}
										description={t('settings.notify_preview_hint')}
										checked={store.flag('notifications.preview')}
										disabled={!store.flag('notifications.enabled')}
										onchange={flag('notifications.preview')}
									/>
								</div>
							{/if}
							{#if show('dnd')}
								<div class="row" data-row="dnd">
									<Switch
										label={t('settings.dnd')}
										checked={dnd}
										onchange={setDnd}
									/>
								</div>
							{/if}
							{#if show('notify_focused')}
								<div class="row" data-row="notify_focused">
									<Switch
										label={t('settings.notify_focused')}
										checked={store.flag('notifications.when_focused')}
										disabled={!store.flag('notifications.enabled')}
										onchange={flag('notifications.when_focused')}
									/>
								</div>
							{/if}
						{:else if s.id === 'system'}
							{#if show('autostart')}
								<div class="row" data-row="autostart">
									<Switch
										label={t('settings.autostart')}
										checked={autostart}
										onchange={onAutostart}
									/>
								</div>
							{/if}
							{#if show('start_in_tray')}
								<div class="row" data-row="start_in_tray">
									<Switch
										label={t('settings.start_in_tray')}
										checked={store.flag('tray.start_in_tray')}
										onchange={flag('tray.start_in_tray')}
									/>
								</div>
							{/if}
							{#if show('minimize_to_tray')}
								<div class="row" data-row="minimize_to_tray">
									<Switch
										label={t('settings.minimize_to_tray')}
										checked={store.flag('tray.minimize_to_tray')}
										onchange={flag('tray.minimize_to_tray')}
									/>
								</div>
							{/if}
							{#if show('close_to_tray')}
								<div class="row" data-row="close_to_tray">
									<Switch
										label={t('settings.close_to_tray')}
										checked={store.flag('tray.close_to_tray')}
										onchange={flag('tray.close_to_tray')}
									/>
								</div>
							{/if}
						{:else if s.id === 'sharing'}
							{#if sharesApi && store.loaded}
								<SharingSettings
									{store}
									api={sharesApi}
									peers={trusted}
									pickFolder={sharesApi.pickFolder ?? pickFolder}
									desktop={isDesktop}
									{storage}
									{show}
								/>
							{/if}
						{:else if s.id === 'network'}
							{#if stores.health.status && !hits}
								<NetworkDiagnostics status={stores.health.status} />
							{/if}
							{#if store.loaded}
								<NetworkSettings {store} {show} />
							{/if}
						{:else if s.id === 'peers'}
							{#each [{ id: 'trusted', label: 'settings.trusted_peers', empty: 'settings.none_trusted', list: trusted }, { id: 'blocked', label: 'settings.blocked_peers', empty: 'settings.none_blocked', list: blocked }] as const as g (g.id)}
								{#if show(g.id)}
									<div class="row" data-row={g.id}>
										<h3>{t(g.label)}</h3>
										{#if g.list.length}
											<ul class="peers">
												{#each g.list as p (p.id)}
													<li>
														<Avatar
															id={p.id}
															name={shown(p)}
															size="sm"
														/>
														<span class="peer-name">{shown(p)}</span>
														{#if g.id === 'trusted'}
															<Button
																size="sm"
																variant="ghost"
																onclick={() =>
																	setTrust(p, 'unknown')}
															>
																{t('peers.revoke_trust')}
															</Button>
															<Button
																size="sm"
																variant="ghost"
																onclick={() =>
																	setTrust(p, 'blocked')}
															>
																{t('peers.block')}
															</Button>
														{:else}
															<Button
																size="sm"
																onclick={() =>
																	setTrust(p, 'unknown')}
															>
																{t('peers.unblock')}
															</Button>
														{/if}
													</li>
												{/each}
											</ul>
										{:else}
											<p class="hint">{t(g.empty)}</p>
										{/if}
									</div>
								{/if}
							{/each}
							{#if show('v1_upgrade')}
								<div class="row" data-row="v1_upgrade">
									<RadioGroup
										label={t('settings.v1_upgrade')}
										options={[
											{ value: 'auto', label: t('settings.v1_upgrade_auto') },
											{ value: 'ask', label: t('settings.v1_upgrade_ask') }
										]}
										value={store.get('trust.v1_upgrade')}
										onchange={setV1Upgrade}
									/>
								</div>
							{/if}
							{#if show('v1_compat')}
								<div class="row" data-row="v1_compat">
									<Switch
										label={t('settings.v1_compat')}
										description={t('settings.v1_compat_hint')}
										checked={store.flag('compat.v1_enabled')}
										onchange={flag('compat.v1_enabled')}
									/>
								</div>
							{/if}
							{#if show('reject_downgrade')}
								<div class="row" data-row="reject_downgrade">
									<Switch
										label={t('settings.reject_downgrade')}
										description={t('settings.reject_downgrade_hint')}
										checked={store.flag('compat.reject_downgrade')}
										onchange={flag('compat.reject_downgrade')}
									/>
								</div>
							{/if}
						{:else if s.id === 'language'}
							{#if show('language')}
								<div class="row narrow" data-row="language">
									<Select
										label={t('settings.language')}
										options={languageOptions}
										value={store.get('i18n.language')}
										onchange={onLanguage}
									/>
								</div>
							{/if}
						{:else if s.id === 'data'}
							{#if show('legacy_import')}
								<div class="row" data-row="legacy_import">
									<h3>{t('settings.legacy_import')}</h3>
									<LegacyImport
										{api}
										peerId={identity?.peer_id}
										pickFile={pickDatabase}
										onimported={() => void store.load().catch(() => {})}
									/>
								</div>
							{/if}
						{:else if s.id === 'updates' && updates}
							<UpdateSettings {updates} {show} pickPackage={pickUpdatePackage} />
						{:else if s.id === 'about'}
							{#if show('version')}
								<dl class="row about" data-row="version">
									<dt>{t('settings.version')}</dt>
									<dd>{info?.version ?? '—'}</dd>
									<dt>{t('settings.platform')}</dt>
									<dd>{platform}</dd>
								</dl>
							{/if}
						{/if}
					</div>
				</section>
			{/each}
		</div>
	</div>
</section>

<style>
	.settings {
		display: flex;
		flex-direction: column;
		block-size: 100%;
		min-block-size: 0;
		inline-size: 100%;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-4) var(--space-4) var(--space-3);
		border-block-end: 1px solid var(--border);
	}
	h1 {
		flex: 1;
		margin: 0;
		font-size: var(--text-xl);
	}
	.search {
		flex: 0 1 320px;
		min-inline-size: 200px;
	}
	.body {
		display: flex;
		flex: 1;
		min-block-size: 0;
	}
	nav {
		display: flex;
		flex: 0 0 200px;
		flex-direction: column;
		gap: 2px;
		padding: var(--space-3) var(--space-2);
		overflow-y: auto;
		border-inline-end: 1px solid var(--border);
	}
	nav button {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: var(--space-2) var(--space-3);
		border: none;
		border-radius: var(--radius-md);
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-sm);
		text-align: start;
		cursor: pointer;
	}
	nav button:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	nav button.active {
		background: var(--accent-soft);
		color: var(--text);
	}
	.content {
		flex: 1;
		min-inline-size: 0;
		padding: var(--space-2) var(--space-5) var(--space-8);
		overflow-y: auto;
	}
	.group {
		max-inline-size: 760px;
		padding-block: var(--space-4);
		border-block-end: 1px solid var(--border);
		scroll-margin-block-start: var(--space-2);
	}
	.group:last-child {
		border-block-end: none;
	}
	h2 {
		margin: 0 0 var(--space-3);
		font-size: var(--text-lg);
	}
	h3 {
		margin: 0;
		font-size: var(--text-md);
	}
	.rows {
		display: grid;
		gap: var(--space-4);
	}
	.row {
		display: grid;
		gap: var(--space-2);
	}
	.row.narrow,
	.narrow {
		max-inline-size: 320px;
	}
	.row.inline {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
	}
	.label {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
		user-select: text;
	}
	.code {
		display: grid;
	}
	.hint {
		margin: 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.wide {
		flex-basis: 100%;
	}
	.error {
		margin: 0;
		color: var(--danger);
		font-size: var(--text-sm);
	}
	.path {
		flex: 1 1 200px;
		min-inline-size: 0;
		overflow: hidden;
		color: var(--text-muted);
		font-size: var(--text-sm);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	input[type='color'] {
		inline-size: 40px;
		block-size: 28px;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: transparent;
		cursor: pointer;
	}
	.peers {
		display: grid;
		gap: var(--space-1);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.peers li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.peer-name {
		flex: 1;
		min-inline-size: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.about {
		grid-template-columns: auto 1fr;
		gap: var(--space-1) var(--space-4);
		margin: 0;
	}
	.about dt {
		color: var(--text-muted);
	}
	.about dd {
		margin: 0;
		user-select: text;
	}
	.nomatch {
		margin: var(--space-6) 0;
		color: var(--text-muted);
		text-align: center;
	}
	@media (max-width: 720px) {
		header {
			padding-inline-start: calc(var(--space-4) + 40px);
		}
		nav {
			display: none;
		}
		.content {
			padding-inline: var(--space-4);
		}
	}
</style>
