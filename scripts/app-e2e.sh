#!/usr/bin/env bash
# T-1304: E2E of the real app through tauri-driver (Linux and Windows).
#
# Linux: a virtual display in its own D-Bus session, with a throwaway HOME
# and data dirs and no LAN discovery, so it never touches the desktop, the
# real profile or the network. Needs WebKitWebDriver (webkit2gtk-driver).
# Windows (Git Bash, CI): msedgedriver from $EDGE_WEBDRIVER; known folders
# cannot be redirected there, so run it on a throwaway machine only.
# E2E_EDGE_VERBOSE=1 talks to msedgedriver directly with a verbose log.
# The peer is nodetalk-cli on 127.0.0.1.
#
#   NODETALK_BIN=target/debug/nodetalk scripts/app-e2e.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*) WINDOWS=1 EXE=.exe ;;
*) WINDOWS=0 EXE= ;;
esac

if [ "$WINDOWS" = 0 ] && [ "${1:-}" != "--inner" ]; then
	exec dbus-run-session -- xvfb-run -a -s "-screen 0 1280x800x24" "$0" --inner
fi

export NODETALK_BIN="$(realpath "${NODETALK_BIN:-$ROOT/target/release/nodetalk$EXE}")"
export NODETALK_CLI="$(realpath "${NODETALK_CLI:-$ROOT/target/debug/nodetalk-cli$EXE}")"
if [ "$WINDOWS" = 1 ]; then
	NATIVE="${EDGE_WEBDRIVER:-${EDGEWEBDRIVER:+$EDGEWEBDRIVER/msedgedriver.exe}}"
	NATIVE="${NATIVE:-$(command -v msedgedriver.exe)}"
else
	NATIVE="${WEBKIT_WEBDRIVER:-$(command -v WebKitWebDriver || echo "$ROOT/target/tools/WebKitWebDriver")}"
fi
DRIVER="$(command -v tauri-driver$EXE || true)"
NODE="$(command -v node$EXE)"

export E2E_TMP="$(mktemp -d)"
cleanup() {
	[ -n "${DPID:-}" ] && kill "$DPID" 2>/dev/null || true
	# Native Windows drivers outlive the Git Bash wrapper and hold their log.
	[ "$WINDOWS" = 1 ] && { taskkill //F //IM msedgedriver.exe >/dev/null 2>&1 || true; }
	rm -rf "$E2E_TMP" 2>/dev/null || true
}
trap cleanup EXIT

# The app inherits this environment from the drivers.
export NODETALK_NO_LAN=1 NODETALK_NO_UPDATES=1 NODETALK_NO_IMPORT=1 NO_PROXY='*' no_proxy='*'
if [ "$WINDOWS" = 0 ]; then
	export HOME="$E2E_TMP/home" XDG_DATA_HOME="$E2E_TMP/data" XDG_CONFIG_HOME="$E2E_TMP/config" \
		XDG_CACHE_HOME="$E2E_TMP/cache"
	mkdir -p "$HOME"
fi
if [ "$WINDOWS" = 1 ] && [ -n "${E2E_EDGE_VERBOSE:-}" ]; then
	# Debugging: msedgedriver directly, with a verbose log of the session.
	export E2E_NATIVE=edge
	"$NATIVE" --port=4444 --verbose --log-path="$(cygpath -w "$E2E_TMP/driver.log")" >/dev/null 2>&1 &
else
	"$DRIVER" --port 4444 --native-driver "$NATIVE" >"$E2E_TMP/driver.log" 2>&1 &
fi
DPID=$!
for _ in $(seq 1 100); do
	curl -s --noproxy '*' http://127.0.0.1:4444/status >/dev/null 2>&1 && break
	sleep 0.1
done
status=0
"$NODE" --test --test-concurrency=1 "$ROOT"/tests/app-e2e/*.test.mjs || status=$?
if [ "$status" -ne 0 ]; then
	echo "--- driver log"; grep -v "^\\[.*DEBUG" "$E2E_TMP/driver.log" | tail -80 || true
	for f in "$E2E_TMP"/cli*.log; do [ -f "$f" ] && { echo "--- $f"; tail -20 "$f"; }; done
	if [ "$WINDOWS" = 1 ]; then
		# Did the app itself fail? Run it directly for a few seconds.
		kill "$DPID" 2>/dev/null || true
		# With a fixed DevTools port: does the WebView2 honour the driver's
		# environment, and where does it write DevToolsActivePort?
		WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333 \
			"$NODETALK_BIN" >"$E2E_TMP/app.out" 2>&1 &
		APID=$!
		sleep 10
		echo "--- DevTools on 9333: $(curl -s --noproxy '*' -m 3 http://127.0.0.1:9333/json/version | head -c 300)"
		echo "--- DevToolsActivePort files:"
		find "$LOCALAPPDATA" "$TEMP" "$(dirname "$NODETALK_BIN")" -name DevToolsActivePort 2>/dev/null | head
		echo "--- WebView2 processes:"
		powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Select-Object -First 3 -ExpandProperty CommandLine" | cut -c1-400 || true
		if kill -0 "$APID" 2>/dev/null; then echo "--- app still running after 10 s"; kill "$APID"; else wait "$APID"; echo "--- app exited with $?"; fi
		echo "--- app output"; cat "$E2E_TMP/app.out"
	fi
	logs="${XDG_DATA_HOME:-$E2E_TMP}"
	[ "$WINDOWS" = 1 ] && logs="$APPDATA/org.nodetalk.app"
	find "$logs" -name '*.log' -path '*logs*' -exec sh -c 'echo "--- $1"; tail -40 "$1"' _ {} \; 2>/dev/null || true
fi
exit "$status"
