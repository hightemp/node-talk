// Settings screen layout (T-812, PRD §5.8): sections, their rows and the
// settings search. Rows are rendered by SettingsScreen; this file only
// knows what exists and how to find it.
import { t, type MessageKey } from '#lib/i18n/index.ts';
import type { IconName } from '#lib/icons/index.ts';

export type SectionId =
	| 'profile'
	| 'appearance'
	| 'chat'
	| 'files'
	| 'sharing'
	| 'notifications'
	| 'system'
	| 'network'
	| 'peers'
	| 'language'
	| 'data'
	| 'updates'
	| 'about';

export interface SectionDef {
	id: SectionId;
	title: MessageKey;
	icon: IconName;
	/** Desktop only (start with OS, tray). */
	desktop?: boolean;
}

export const SECTIONS: SectionDef[] = [
	{ id: 'profile', title: 'settings.section_profile', icon: 'peer' },
	{ id: 'appearance', title: 'settings.section_appearance', icon: 'appearance' },
	{ id: 'chat', title: 'settings.section_chat', icon: 'chats' },
	{ id: 'files', title: 'settings.section_files', icon: 'file' },
	{ id: 'sharing', title: 'settings.section_sharing', icon: 'folder' },
	{ id: 'notifications', title: 'settings.section_notifications', icon: 'notifications' },
	{ id: 'system', title: 'settings.section_system', icon: 'settings', desktop: true },
	{ id: 'network', title: 'settings.section_network', icon: 'network' },
	{ id: 'peers', title: 'settings.section_peers', icon: 'trusted' },
	{ id: 'language', title: 'settings.section_language', icon: 'language' },
	{ id: 'data', title: 'settings.section_data', icon: 'download' },
	{ id: 'updates', title: 'settings.section_updates', icon: 'refresh' },
	{ id: 'about', title: 'settings.section_about', icon: 'info' }
];

export interface RowDef {
	id: string;
	section: SectionId;
	label: MessageKey;
	/** Extra words that should find the row (English, any locale). */
	keywords?: string[];
}

const row = (section: SectionId, id: string, label: MessageKey, keywords?: string[]): RowDef => ({
	id,
	section,
	label,
	keywords
});

export const ROWS: RowDef[] = [
	row('profile', 'display_name', 'settings.display_name', ['nickname', 'nick']),
	row('profile', 'peer_id', 'settings.peer_id', ['id']),
	row('profile', 'safety_code', 'settings.safety_code', ['fingerprint', 'verify', 'key']),
	row('appearance', 'theme_mode', 'settings.theme_mode', ['dark', 'light', 'theme']),
	row('appearance', 'palettes', 'settings.palettes', ['theme', 'colors', 'palette']),
	row('appearance', 'accent', 'settings.accent', ['color']),
	row('appearance', 'density', 'settings.density', ['compact', 'spacing']),
	row('appearance', 'scale', 'settings.scale', ['zoom', 'size', 'font']),
	row('appearance', 'message_style', 'settings.message_style', ['bubbles', 'list']),
	row('appearance', 'titlebar', 'settings.titlebar', ['window', 'frame', 'decorations']),
	row('chat', 'send_key', 'settings.send_key', ['enter', 'keyboard']),
	row('chat', 'read_receipts', 'settings.read_receipts', ['seen', 'read']),
	row('chat', 'markdown', 'settings.markdown', ['markdown', 'formatting', 'bold', 'code']),
	row('chat', 'queue_ttl', 'settings.queue_ttl', ['offline', 'queue']),
	row('files', 'downloads_dir', 'settings.downloads_dir', ['folder', 'save', 'download']),
	row('files', 'auto_accept', 'settings.auto_accept', ['automatic', 'accept']),
	row('files', 'thumbs', 'settings.files_thumbs', ['thumbnail', 'preview', 'picture', 'grid']),
	row('files', 'parallel', 'settings.parallel', ['simultaneous', 'concurrent']),
	row('files', 'chunk_size', 'settings.chunk_size', ['speed', 'block', 'chunk']),
	row('sharing', 'sharing_enabled', 'sharing.enabled', ['share', 'sharing', 'remote', 'access']),
	row('sharing', 'shares', 'sharing.shares', [
		'share',
		'sharing',
		'folder',
		'whole computer',
		'drive',
		'rights'
	]),
	row('notifications', 'device_permissions', 'settings.device_permissions', [
		'permission',
		'battery',
		'background',
		'android'
	]),
	row('notifications', 'foreground_service', 'settings.foreground_service', [
		'background',
		'service',
		'android',
		'keep alive'
	]),
	row('notifications', 'notify_enabled', 'settings.notify_enabled', ['alert']),
	row('notifications', 'notify_preview', 'settings.notify_preview', ['privacy', 'text']),
	row('notifications', 'dnd', 'settings.dnd', ['do not disturb', 'quiet', 'mute']),
	row('notifications', 'notify_focused', 'settings.notify_focused', ['active', 'focus']),
	row('system', 'autostart', 'settings.autostart', ['login', 'boot', 'startup']),
	row('system', 'start_in_tray', 'settings.start_in_tray', ['minimized', 'hidden']),
	row('system', 'minimize_to_tray', 'settings.minimize_to_tray', ['tray']),
	row('system', 'close_to_tray', 'settings.close_to_tray', ['tray', 'quit']),
	row('network', 'discovery_port', 'settings.discovery_port', ['udp', 'port']),
	row('network', 'multicast_port', 'settings.multicast_port', ['udp', 'port']),
	row('network', 'multicast_group', 'settings.multicast_group', ['address', 'ip']),
	row('network', 'tcp_port', 'settings.tcp_port', ['port', 'listen']),
	row('network', 'peer_timeout', 'settings.peer_timeout', ['offline', 'seconds']),
	row('peers', 'trusted', 'settings.trusted_peers', ['trust', 'revoke']),
	row('peers', 'blocked', 'settings.blocked_peers', ['block', 'unblock']),
	row('peers', 'v1_upgrade', 'settings.v1_upgrade', ['encryption', 'key', 'tofu', 'upgrade']),
	row('peers', 'v1_compat', 'settings.v1_compat', [
		'compatibility',
		'0.1',
		'old version',
		'outdated',
		'v1'
	]),
	row('peers', 'reject_downgrade', 'settings.reject_downgrade', [
		'encryption',
		'downgrade',
		'v1'
	]),
	row('language', 'language', 'settings.language', ['locale', 'english', 'russian']),
	row('data', 'legacy_import', 'settings.legacy_import', [
		'import',
		'0.1',
		'old version',
		'migrate',
		'history',
		'backup'
	]),
	row('updates', 'update_mode', 'settings.update_mode', [
		'update',
		'upgrade',
		'automatic',
		'offline'
	]),
	row('updates', 'update_channel', 'settings.update_channel', [
		'update',
		'beta',
		'stable',
		'channel'
	]),
	row('updates', 'update_check', 'settings.update_check', [
		'update',
		'check',
		'version',
		'file',
		'ntupdate'
	]),
	row('about', 'version', 'settings.version', ['about', 'build'])
];

/** Sections shown on this platform. */
export const visibleSections = (desktop: boolean): SectionDef[] =>
	SECTIONS.filter((s) => desktop || !s.desktop);

const fold = (s: string) => s.toLocaleLowerCase().normalize('NFKD').replace(/\p{M}/gu, '');

/**
 * Rows where every word of `query` starts a word of their label, section
 * title or keywords (current locale and English keywords). Empty query:
 * `null`.
 */
export function searchRows(query: string, sections: SectionDef[]): Set<string> | null {
	const words = fold(query).split(/\s+/).filter(Boolean);
	if (!words.length) return null;
	const shown = new Set(sections.map((s) => s.id));
	const titles = new Map(sections.map((s) => [s.id, t(s.title)]));
	const hits = new Set<string>();
	for (const r of ROWS) {
		if (!shown.has(r.section)) continue;
		const hay = fold([t(r.label), titles.get(r.section), ...(r.keywords ?? [])].join(' '));
		// Word starts only, so "port" does not find "Import"; a word with
		// punctuation ("0.1") is looked up as it is.
		const starts = hay.split(/[^\p{L}\p{N}]+/u);
		const found = (w: string) =>
			/[^\p{L}\p{N}]/u.test(w) ? hay.includes(w) : starts.some((s) => s.startsWith(w));
		if (words.every(found)) hits.add(r.id);
	}
	return hits;
}
