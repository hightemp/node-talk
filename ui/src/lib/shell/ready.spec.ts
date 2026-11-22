import { describe, expect, it, vi } from 'vitest';

const { windowReady } = vi.hoisted(() => ({ windowReady: vi.fn() }));
vi.mock('#lib/ipc/index.ts', () => ({ commands: { windowReady } }));

const { signalReady } = await import('./ready.ts');

describe('signalReady', () => {
	it('tells the shell the first frame is painted', async () => {
		windowReady.mockResolvedValue(null);
		await signalReady();
		expect(windowReady).toHaveBeenCalledOnce();
	});

	it('never throws outside Tauri (browser dev, tests)', async () => {
		windowReady.mockRejectedValue(new Error('no tauri'));
		await expect(signalReady()).resolves.toBeUndefined();
	});
});
