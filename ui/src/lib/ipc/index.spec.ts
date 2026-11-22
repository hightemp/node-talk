import { beforeEach, describe, expect, it, vi } from 'vitest';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const { getAppInfo } = await import('./index.ts');

describe('ipc', () => {
	beforeEach(() => {
		invoke.mockReset();
	});

	it('getAppInfo invokes the app_info command and returns its result', async () => {
		invoke.mockResolvedValue({ version: '1.0.0', platform: 'linux' });
		await expect(getAppInfo()).resolves.toEqual({ version: '1.0.0', platform: 'linux' });
		expect(invoke).toHaveBeenCalledWith('app_info');
	});

	it('getAppInfo propagates IPC failures', async () => {
		invoke.mockImplementation(() => Promise.reject(new Error('no tauri')));
		await expect(getAppInfo()).rejects.toThrow('no tauri');
	});
});
