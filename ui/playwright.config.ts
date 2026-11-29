// Browser E2E checks of the UI on the demo backend (T-1301, T-1303):
// accessibility (axe), keyboard navigation and visual snapshots. The app
// itself (Tauri + core) is covered by tauri-driver (T-1304).
import { defineConfig, devices } from '@playwright/test';

const PORT = 4179;
// The dev machine may route HTTP through a proxy; the preview is local.
process.env.NO_PROXY = process.env.no_proxy = '127.0.0.1,localhost';

export default defineConfig({
	testDir: 'e2e',
	// Snapshots depend on fonts: they run only in the pinned container
	// (scripts/ui-visual.sh sets NT_VISUAL).
	testIgnore: process.env.NT_VISUAL ? [] : ['visual.spec.ts'],
	outputDir: 'test-results',
	fullyParallel: true,
	forbidOnly: !!process.env.CI,
	retries: process.env.CI ? 1 : 0,
	workers: process.env.CI ? 2 : 4,
	reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
	snapshotPathTemplate: '{testDir}/__screenshots__/{testFilePath}/{arg}{ext}',
	expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, animations: 'disabled' } },
	use: {
		baseURL: `http://127.0.0.1:${PORT}`,
		locale: 'en-US',
		timezoneId: 'UTC',
		trace: 'retain-on-failure'
	},
	projects: [
		{
			name: 'chromium',
			use: { ...devices['Desktop Chrome'], viewport: { width: 1200, height: 760 } }
		}
	],
	webServer: {
		command: `npm run build && npx vite preview --host 127.0.0.1 --port ${PORT} --strictPort`,
		url: `http://127.0.0.1:${PORT}`,
		reuseExistingServer: !process.env.CI,
		timeout: 180_000
	}
});
