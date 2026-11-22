// Tauri serves the UI as a static single-page app: no SSR, no prerendering
// of data. adapter-static emits an index.html fallback (see vite.config.ts).
export const ssr = false;
export const prerender = false;
