import { beforeEach, describe, expect, it, vi } from 'vitest';

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const { ApiErrorException, call, commands, getAppInfo } = await import('./index.ts');

describe('ipc', () => {
	beforeEach(() => {
		invoke.mockReset();
	});

	it('getAppInfo invokes the app_info command and returns its result', async () => {
		invoke.mockResolvedValue({ version: '1.0.0', platform: 'linux' });
		await expect(getAppInfo()).resolves.toEqual({ version: '1.0.0', platform: 'linux' });
		expect(invoke).toHaveBeenCalledWith('app_info', undefined, undefined);
	});

	it('call() unwraps successful results', async () => {
		invoke.mockResolvedValue([]);
		await expect(call(commands.peers())).resolves.toEqual([]);
		expect(invoke).toHaveBeenCalledWith('peers', undefined, undefined);
	});

	it('call() turns API errors into a typed exception', async () => {
		// Tauri rejects failed commands with the serialized error object itself.
		invoke.mockImplementation(() =>
			// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
			Promise.reject({ kind: 'not_trusted', message: 'peer x is not trusted' })
		);
		const error: unknown = await call(commands.sendText('x', 'hi', null)).catch(
			(e: unknown) => e
		);
		expect(error).toBeInstanceOf(ApiErrorException);
		expect((error as InstanceType<typeof ApiErrorException>).kind).toBe('not_trusted');
		expect((error as Error).message).toBe('peer x is not trusted');
		expect(invoke).toHaveBeenCalledWith(
			'send_text',
			{ peerId: 'x', body: 'hi', replyTo: null },
			undefined
		);
	});

	it('transport failures propagate unchanged', async () => {
		invoke.mockImplementation(() => Promise.reject(new Error('no tauri')));
		await expect(call(commands.peers())).rejects.toThrow('no tauri');
	});
});
