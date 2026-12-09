// App commands (T-711): one list feeds the command palette, the shortcut
// registry and the shortcuts help sheet (FR-U5, FR-U6).
import { t, type MessageKey } from '#lib/i18n/index.ts';
import type { IconName } from '#lib/icons/index.ts';
import type { NavState } from '#lib/shell/nav.svelte.ts';
import type { ShortcutRegistry } from '#lib/shell/shortcuts.ts';

export type CommandGroup = 'navigation' | 'actions' | 'view' | 'help';

export const COMMAND_GROUPS: CommandGroup[] = ['navigation', 'actions', 'view', 'help'];

/** Section headings of the palette and the shortcuts sheet. */
export const GROUP_LABELS: Record<CommandGroup | 'peers', MessageKey> = {
	peers: 'palette.group.peers',
	navigation: 'palette.group.navigation',
	actions: 'palette.group.actions',
	view: 'palette.group.view',
	help: 'palette.group.help'
};

export interface Command {
	id: string;
	group: CommandGroup;
	title: () => string;
	icon?: IconName;
	/** Shortcut specs; the first is displayed. */
	keys?: string[];
	/** Shortcut handled elsewhere (zoom: lockdown); shown, not bound. */
	external?: boolean;
	/** Hidden from the palette (but still bound). */
	hidden?: boolean;
	run: () => void;
	when?: () => boolean;
}

export type ZoomAction = 'zoom-in' | 'zoom-out' | 'zoom-reset';

export interface CommandContext {
	nav: NavState;
	/** Chat ids in list order (next / previous chat). */
	chatIds: () => string[];
	openPalette: () => void;
	openHelp: () => void;
	openAddPeer: () => void;
	/** In-chat search (T-811); only offered while a chat is open. */
	openChatSearch: () => void;
	openGlobalSearch: () => void;
	dnd: () => boolean;
	setDnd: (on: boolean) => void;
	dark: () => boolean;
	setDark: (dark: boolean) => void;
	zoom: (action: ZoomAction) => void;
}

/** Next (`1`) or previous (`-1`) chat, wrapping around. */
export function neighborChat(ids: string[], current: string | null, dir: 1 | -1): string | null {
	if (!ids.length) return null;
	const i = current === null ? -1 : ids.indexOf(current);
	if (i === -1) return dir === 1 ? ids[0] : ids[ids.length - 1];
	return ids[(i + dir + ids.length) % ids.length];
}

export function buildCommands(c: CommandContext): Command[] {
	const step = (dir: 1 | -1) => () => {
		const id = neighborChat(c.chatIds(), c.nav.peerId, dir);
		if (id) c.nav.openChat(id);
	};
	const hasChats = () => c.chatIds().length > 0;
	return [
		{
			id: 'palette.open',
			group: 'help',
			title: () => t('cmd.palette'),
			icon: 'search',
			keys: ['Mod+K'],
			hidden: true,
			run: c.openPalette
		},
		{
			id: 'go.chats',
			group: 'navigation',
			title: () => t('cmd.go_chats'),
			icon: 'chats',
			keys: ['Mod+1'],
			run: () => c.nav.go('chats')
		},
		{
			id: 'go.transfers',
			group: 'navigation',
			title: () => t('cmd.go_transfers'),
			icon: 'transfers',
			keys: ['Mod+2'],
			run: () => c.nav.go('transfers')
		},
		{
			id: 'go.events',
			group: 'navigation',
			title: () => t('cmd.go_events'),
			icon: 'events',
			keys: ['Mod+3'],
			run: () => c.nav.go('events')
		},
		{
			id: 'go.files',
			group: 'navigation',
			title: () => t('cmd.go_files'),
			icon: 'folder',
			keys: ['Mod+4'],
			run: () => c.nav.go('files')
		},
		{
			id: 'go.settings',
			group: 'navigation',
			title: () => t('cmd.go_settings'),
			icon: 'settings',
			keys: ['Mod+,'],
			run: () => c.nav.go('settings')
		},
		{
			id: 'chat.next',
			group: 'navigation',
			title: () => t('cmd.chat_next'),
			icon: 'forward',
			keys: ['Ctrl+Tab', 'Alt+ArrowDown'],
			run: step(1),
			when: hasChats
		},
		{
			id: 'chat.prev',
			group: 'navigation',
			title: () => t('cmd.chat_prev'),
			icon: 'back',
			keys: ['Ctrl+Shift+Tab', 'Alt+ArrowUp'],
			run: step(-1),
			when: hasChats
		},
		{
			id: 'peer.add',
			group: 'actions',
			title: () => t('cmd.add_peer'),
			icon: 'add-peer',
			keys: ['Mod+N'],
			run: c.openAddPeer
		},
		{
			id: 'search.chat',
			group: 'actions',
			title: () => t('cmd.search_chat'),
			icon: 'search',
			keys: ['Mod+F'],
			run: c.openChatSearch,
			when: () => c.nav.section === 'chats' && !!c.nav.peerId
		},
		{
			id: 'search.global',
			group: 'actions',
			title: () => t('cmd.search_all'),
			icon: 'search',
			keys: ['Mod+Shift+F'],
			run: c.openGlobalSearch
		},
		{
			id: 'dnd.toggle',
			group: 'actions',
			title: () => t(c.dnd() ? 'cmd.dnd_off' : 'cmd.dnd_on'),
			icon: 'dnd',
			keys: ['Mod+Shift+D'],
			run: () => c.setDnd(!c.dnd())
		},
		{
			id: 'theme.toggle',
			group: 'view',
			title: () => t(c.dark() ? 'cmd.theme_light' : 'cmd.theme_dark'),
			icon: 'theme-system',
			keys: ['Mod+Shift+L'],
			run: () => c.setDark(!c.dark())
		},
		{
			id: 'zoom.in',
			group: 'view',
			title: () => t('cmd.zoom_in'),
			keys: ['Mod+='],
			external: true,
			run: () => c.zoom('zoom-in')
		},
		{
			id: 'zoom.out',
			group: 'view',
			title: () => t('cmd.zoom_out'),
			keys: ['Mod+-'],
			external: true,
			run: () => c.zoom('zoom-out')
		},
		{
			id: 'zoom.reset',
			group: 'view',
			title: () => t('cmd.zoom_reset'),
			keys: ['Mod+0'],
			external: true,
			run: () => c.zoom('zoom-reset')
		},
		{
			id: 'help.shortcuts',
			group: 'help',
			title: () => t('cmd.shortcuts'),
			icon: 'shortcuts',
			keys: ['Mod+/'],
			run: c.openHelp
		}
	];
}

/** Registers every command shortcut; returns the unbinder. */
export function bindShortcuts(registry: ShortcutRegistry, commands: Command[]): () => void {
	const offs = commands
		.filter((c) => c.keys?.length && !c.external)
		.map((c) => registry.register({ id: c.id, keys: c.keys!, run: c.run, when: c.when }));
	return () => offs.forEach((off) => off());
}
