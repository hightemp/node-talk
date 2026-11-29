# NodeTalk developer commands. Thin wrappers over the pnpm / cargo scripts
# in package.json, so CI and `make` run the same thing.
#
#   make            list targets
#   make dev        run the desktop app (Tauri + Vite)
#   make check      everything CI checks: lint + tests
#
# Node comes from .nvmrc through nvm when nvm is installed; otherwise the
# Node on PATH is used (it must match `engines` in package.json).

SHELL := bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

NVM_SH ?= $(HOME)/.nvm/nvm.sh
NODE_ENV_SETUP := if [ -s "$(NVM_SH)" ]; then . "$(NVM_SH)" >/dev/null && nvm use >/dev/null; fi;
PNPM := $(NODE_ENV_SETUP) pnpm

# Isolated, network-free run: separate data dir, no LAN discovery.
SANDBOX ?= $(CURDIR)/target/sandbox

ARGS ?=

.PHONY: help install dev dev-ui dev-sandbox build build-ui \
	test test-rust test-ui test-scripts test-e2e test-app-e2e test-visual test-visual-update \
	lint format check bench measure-startup coverage \
	bindings icons deny version-check cli legacy clean android-dev android-apk android-unit android-smoke

help: ## Show this help
	@awk 'BEGIN { FS = ":.*## " } /^[a-zA-Z0-9_-]+:.*## / { printf "  \033[36m%-14s\033[0m %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

install: ## Install JS dependencies (pnpm via corepack)
	$(PNPM) install

# WebKitGTK loads the dev server through http(s)_proxy too; an
# authenticating proxy then loops ("Message was restarted too many times").
DEV_NO_PROXY = NO_PROXY="localhost,127.0.0.1$${NO_PROXY:+,$$NO_PROXY}" no_proxy="localhost,127.0.0.1$${no_proxy:+,$$no_proxy}"

dev: ## Run the desktop app in development mode
	$(NODE_ENV_SETUP) $(DEV_NO_PROXY) pnpm dev

dev-ui: ## Run only the UI in a browser, on the demo backend
	$(PNPM) dev:ui

dev-sandbox: ## Run the app with a throwaway data dir, no LAN, no 0.1.x import (SANDBOX=dir)
	mkdir -p "$(SANDBOX)"
	$(NODE_ENV_SETUP) $(DEV_NO_PROXY) NODETALK_NO_LAN=1 NODETALK_NO_IMPORT=1 XDG_DATA_HOME="$(SANDBOX)" pnpm dev

build: ## Build release bundles for this platform
	$(PNPM) build

build-ui: ## Build the static UI only
	$(PNPM) --filter ui build

test: ## Run all tests (scripts, Rust, UI)
	$(PNPM) test

test-rust: ## Run the Rust workspace tests
	cargo test --workspace

test-ui: ## Run the UI tests (Vitest, Chromium)
	$(PNPM) test:ui

test-e2e: ## Browser E2E on the demo UI: axe accessibility audit, keyboard navigation
	$(PNPM) --filter ui e2e

test-app-e2e: ## E2E of the real app via tauri-driver on Xvfb (NODETALK_BIN, default release build)
	./scripts/app-e2e.sh

test-visual: ## Visual snapshots (T-1303) in the pinned Playwright container (needs Docker)
	./scripts/ui-visual.sh

test-visual-update: ## Re-take the visual snapshots after an intended UI change
	./scripts/ui-visual.sh --update-snapshots

test-scripts: ## Run the tests of the repo scripts
	$(PNPM) test:scripts

lint: ## fmt, clippy, cargo deny, prettier, eslint, svelte-check, i18n, CSS
	$(PNPM) lint

format: ## Format Rust and UI code
	$(PNPM) format

check: lint test ## Everything CI checks

measure-startup: ## Start time and memory of the release app on Xvfb (NFR-1, NFR-3; after tauri build)
	./scripts/measure-startup.sh target/release/nodetalk 5

bench: ## Transfer throughput benchmark (NFR-4, release build)
	cargo test --release -p nodetalk-core --test chunks -- --ignored --nocapture

android-dev: ## Run on an Android device or emulator (needs the Android SDK/NDK)
	$(PNPM) tauri android dev

android-unit: ## Kotlin unit tests of the Android app (after one android-apk build)
	cd src-tauri/gen/android && ./gradlew -q :app:testX86_64DebugUnitTest -x rustBuildX86_64Debug

android-smoke: ## Smoke test on a running emulator/device (ANDROID_SERIAL), x86_64 APK + host CLI
	cargo build -q -p nodetalk-cli
	$(NODE_ENV_SETUP) scripts/android-smoke.sh "$$(find src-tauri/gen/android/app/build/outputs/apk -name '*x86_64*debug*.apk' | head -n1)" target/debug/nodetalk-cli

android-apk: ## Debug APKs per ABI, without Rust debug info (smaller to install)
	$(NODE_ENV_SETUP) CARGO_PROFILE_DEV_DEBUG=0 pnpm tauri android build --debug --apk --split-per-abi

coverage: ## Coverage for the core and the UI (with thresholds)
	$(PNPM) coverage

bindings: ## Regenerate ui/src/lib/ipc/bindings.ts from the Tauri commands
	$(PNPM) bindings

icons: ## Regenerate app icons from assets/
	$(PNPM) icons

deny: ## Check dependency licenses and advisories
	cargo deny check

version-check: ## Check that all manifests carry the same version
	$(PNPM) version:check

cli: ## Run the nodetalk CLI (ARGS="...")
	cargo run -p nodetalk-cli -- $(ARGS)

legacy: ## Build the Qt 0.1.x reference implementation
	$(PNPM) legacy:build

clean: ## Remove build output (target/, ui/build, ui/.svelte-kit)
	cargo clean
	rm -rf ui/build ui/.svelte-kit
