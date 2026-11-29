#!/usr/bin/env bash
# NFR-1 / NFR-3 (T-1302): desktop start time and memory of a release build.
# Runs the app RUNS times on a virtual display (Xvfb) in its own D-Bus
# session with a throwaway data dir and no LAN, so nothing touches the
# desktop, the real profile or the network. The first run is a first start
# (new database and identity); the others reuse that profile.
#
#   scripts/measure-startup.sh [path/to/nodetalk] [RUNS]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${1:-}" = "--once" ]; then MODE=once; shift; else MODE=all; fi
BIN="$(realpath "${1:-$ROOT/target/release/nodetalk}")"
RUNS="${2:-5}"

run_once() {
	local log="$DATA/run.log"
	local t0 t1 pid ms_core ms_ready rss pss priv web
	rm -f "$DATA"/xdg/org.nodetalk.app/logs/*.log 2>/dev/null || true
	t0=$(date +%s%N)
	XDG_DATA_HOME="$DATA/xdg" XDG_CONFIG_HOME="$DATA/cfg" XDG_CACHE_HOME="$DATA/cache" \
		NODETALK_NO_LAN=1 NODETALK_NO_UPDATES=1 NODETALK_NO_IMPORT=1 \
		"$BIN" >"$log" 2>&1 &
	pid=$!
	for _ in $(seq 1 300); do
		grep -qh "startup: window ready" "$DATA"/xdg/org.nodetalk.app/logs/*.log 2>/dev/null && break
		sleep 0.05
	done
	t1=$(date +%s%N)
	ms_core=$(grep -oh "core running after [0-9]*" "$DATA"/xdg/org.nodetalk.app/logs/*.log | grep -o "[0-9]*$" | tail -1)
	ms_ready=$(grep -oh "window ready after [0-9]*" "$DATA"/xdg/org.nodetalk.app/logs/*.log | grep -o "[0-9]*$" | tail -1)
	# Memory after the UI settled (NFR-3: the app process, not the WebView's).
	sleep 5
	rss=$(awk '/VmRSS/ {print int($2/1024)}' /proc/$pid/status)
	# PSS shares the WebKit/GTK libraries among the processes using them;
	# private is what this process alone holds.
	pss=$(awk '/^Pss:/ {print int($2/1024)}' /proc/$pid/smaps_rollup)
	priv=$(awk '/^Private_(Clean|Dirty):/ {s += $2} END {print int(s/1024)}' /proc/$pid/smaps_rollup)
	web=0
	for c in $(pgrep -P "$pid" || true); do
		web=$((web + $(awk '/VmRSS/ {print int($2/1024)}' /proc/$c/status 2>/dev/null || echo 0)))
	done
	kill "$pid"; wait "$pid" 2>/dev/null || true
	printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "${ms_core:-?}" "${ms_ready:-?}" "$(((t1 - t0) / 1000000))" \
		"$rss" "$pss" "$priv" "$web" >"$DATA/result"
}

if [ "$MODE" = once ]; then
	run_once
	exit
fi

DATA="$(mktemp -d)"
trap 'rm -rf "$DATA"' EXIT
export DATA
echo -e "run\tcore_ms\tready_ms\twall_ms\trss_mb\tpss_mb\tprivate_mb\twebview_rss_mb"
for i in $(seq 1 "$RUNS"); do
	printf '%s\t' "$i"
	# xvfb-run is a POSIX sh script: re-enter this script instead of an
	# exported bash function.
	# Daemons of the D-Bus session can keep stdout open: no pipes here.
	rm -f "$DATA/result"
	dbus-run-session -- xvfb-run -a -s "-screen 0 1280x800x24" "$0" --once "$BIN" >/dev/null 2>&1 || true
	cat "$DATA/result" 2>/dev/null || echo "no result"
done
