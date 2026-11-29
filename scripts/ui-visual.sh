#!/usr/bin/env bash
# Visual snapshot tests (T-1303) in the pinned Playwright container, so fonts
# and rendering match CI. Extra arguments go to `playwright test`
# (e.g. --update-snapshots).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(node -p "require('$ROOT/ui/node_modules/@playwright/test/package.json').version")"
exec docker run --rm --ipc=host --init \
	-u "$(id -u):$(id -g)" -e HOME=/tmp -e NT_VISUAL=1 -e CI="${CI:-}" \
	-v "$ROOT":/work -w /work/ui \
	"mcr.microsoft.com/playwright:v${VERSION}-noble" \
	npx playwright test e2e/visual.spec.ts "$@"
