import { describe, expect, it, vi } from 'vitest';

const { getSetting, setSetting, setWindowBackground } = vi.hoisted(() => ({
	getSetting: vi.fn(),
	setSetting: vi.fn(),
	setWindowBackground: vi.fn()
}));
vi.mock('#lib/ipc/index.ts', () => ({
	commands: { getSetting, setSetting, setWindowBackground },
	call: async (
		p: Promise<{ status: 'ok'; data: unknown } | { status: 'error'; error: unknown }>
	) => {
		const r = await p;
		if (r.status === 'error') throw new Error('api');
		return r.data;
	}
}));

vi.mock('#lib/features/settings/api.ts', () => ({
	appSettingsApi: () => ({
		get: async (key: string): Promise<string | null> => {
			const r = (await getSetting(key)) as { data: string | null };
			return r.data;
		}
	})
}));

const { initTheme, useTheme } = await import('./index.ts');

describe('initTheme', () => {
	it('loads saved settings, applies them and is idempotent', async () => {
		getSetting.mockImplementation((key: string) =>
			Promise.resolve({ status: 'ok', data: key === 'ui.theme_mode' ? 'dark' : null })
		);
		setWindowBackground.mockResolvedValue({ status: 'ok', data: null });
		const root = document.createElement('div');
		const theme = await initTheme(root);
		expect(theme.settings.mode).toBe('dark');
		expect(root.dataset.theme).toBe('dark');
		expect(await initTheme(root)).toBe(theme);
		expect(useTheme()).toBe(theme);
	});
});
