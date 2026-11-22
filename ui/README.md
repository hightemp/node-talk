# NodeTalk UI

SvelteKit (Svelte 5, TypeScript) single-page app rendered inside the
Tauri WebView. See [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md) §5.

- `pnpm --filter ui dev` — UI in a browser (Tauri APIs unavailable; mock IPC arrives with T-709)
- `pnpm --filter ui test` — Vitest (component tests run in headless Chromium)
- `pnpm --filter ui check` / `lint` — svelte-check, Prettier, ESLint

Imports use Node subpath imports with explicit extensions:
`import { getAppInfo } from '#lib/ipc/index.ts'`.
