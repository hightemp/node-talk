// In-app navigation (no URL routing needed inside Tauri).
export type Section = 'chats' | 'files' | 'transfers' | 'events' | 'settings';

export class NavState {
	section = $state<Section>('chats');
	peerId = $state<string | null>(null);
	/** Right panel (peer info) open. */
	panelOpen = $state(false);
	/** Message to scroll to after opening a chat (search hit, T-811). */
	focus = $state<{ peerId: string; msgId: string } | null>(null);

	/** Settings section to scroll to when the screen opens. */
	settingsSection = $state<string | null>(null);

	go(section: Section): void {
		this.section = section;
	}

	openSettings(section: string): void {
		this.settingsSection = section;
		this.section = 'settings';
	}

	openChat(peerId: string, msgId?: string): void {
		this.section = 'chats';
		this.peerId = peerId;
		// A fresh object each time, so jumping to the same hit scrolls again.
		this.focus = msgId ? { peerId, msgId } : null;
	}

	/** Back gesture / Escape on narrow layouts. Returns whether it moved. */
	back(): boolean {
		if (this.panelOpen) {
			this.panelOpen = false;
			return true;
		}
		if (this.section === 'chats' && this.peerId) {
			this.peerId = null;
			return true;
		}
		if (this.section !== 'chats') {
			this.section = 'chats';
			return true;
		}
		return false;
	}
}

export const nav = new NavState();
