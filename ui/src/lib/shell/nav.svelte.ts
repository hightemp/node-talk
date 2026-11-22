// In-app navigation (no URL routing needed inside Tauri).
export type Section = 'chats' | 'transfers' | 'events' | 'settings';

export class NavState {
	section = $state<Section>('chats');
	peerId = $state<string | null>(null);
	/** Right panel (peer info) open. */
	panelOpen = $state(false);

	go(section: Section): void {
		this.section = section;
	}

	openChat(peerId: string): void {
		this.section = 'chats';
		this.peerId = peerId;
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
