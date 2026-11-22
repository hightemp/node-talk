import { describe, expect, it, vi } from 'vitest';
import { render } from 'vitest-browser-svelte';
import { page } from 'vitest/browser';
import Page from './+page.svelte';

vi.mock('#lib/ipc/index.ts', () => ({
	getAppInfo: vi.fn(() => Promise.resolve({ version: '1.2.3-test', platform: 'linux' }))
}));

describe('root page', () => {
	it('shows the app name', async () => {
		await render(Page);
		await expect.element(page.getByRole('heading', { level: 1 })).toHaveTextContent('NodeTalk');
	});

	it('shows the version reported by the core', async () => {
		await render(Page);
		await expect.element(page.getByText('1.2.3-test')).toBeInTheDocument();
	});
});
