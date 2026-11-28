import { defineConfig } from 'vitest/config';
import { playwright } from '@vitest/browser-playwright';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import Icons from 'unplugin-icons/vite';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter({ fallback: 'index.html' })
		}),
		// Icons are compiled into Svelte components at build time (offline, tree-shaken).
		Icons({ compiler: 'svelte' })
	],
	// T-1109: the oldest engine supported is Chromium 111 (Android System
	// WebView 111): `color-mix()`, and Svelte's scoped `:where()` selectors
	// and flex `gap` rule out anything before 88. The Android app checks
	// the WebView natively before loading the UI (MainActivity.kt).
	build: { target: 'chrome111', cssTarget: 'chrome111' },
	// Pre-bundle the Tauri plugins so a first browser test run does not
	// trigger a mid-run dependency reload.
	optimizeDeps: {
		include: [
			'@tauri-apps/api/core',
			'@tauri-apps/api/window',
			'@tauri-apps/api/webview',
			'@tauri-apps/plugin-clipboard-manager',
			'@tauri-apps/plugin-dialog',
			'bits-ui'
		]
	},
	test: {
		expect: { requireAssertions: true },
		coverage: {
			provider: 'v8',
			include: ['src/lib/**/*.{ts,svelte}'],
			exclude: ['src/lib/**/*.{test,spec}.ts', 'src/lib/index.ts', 'src/lib/ipc/bindings.ts'],
			// PRD NFR-12: ui/src/lib >= 80 % lines.
			thresholds: { lines: 80 }
		},
		projects: [
			{
				extends: './vite.config.ts',
				test: {
					name: 'client',
					browser: {
						enabled: true,
						provider: playwright(),
						instances: [{ browser: 'chromium', headless: true }]
					},
					include: ['src/**/*.svelte.{test,spec}.{js,ts}'],
					exclude: ['src/lib/server/**']
				}
			},

			{
				extends: './vite.config.ts',
				test: {
					name: 'server',
					environment: 'node',
					include: ['src/**/*.{test,spec}.{js,ts}'],
					exclude: ['src/**/*.svelte.{test,spec}.{js,ts}']
				}
			}
		]
	}
});
