#!/usr/bin/env bash
# Android smoke test (T-1108): install the debug APK on a running emulator
# or device, connect a headless nodetalk-cli peer from the host, and
# exchange a message both ways through the real UI (the app says hello,
# the peer echoes it).
#
#   scripts/android-smoke.sh <app.apk> [nodetalk-cli]
#
# Needs: adb (ANDROID_SERIAL picks the device), node with the UI's
# (Node 22+). The CLI connects through `adb forward`; it stays off the
# LAN (it auto-trusts, so it must not meet real devices) unless
# SMOKE_DISCOVERY=1, which also reports whether the host heard the
# app's UDP announce (it passes an emulator's NAT on some hosts only).
set -euo pipefail

APK=${1:?usage: android-smoke.sh <app.apk> [nodetalk-cli]}
CLI=${2:-target/debug/nodetalk-cli}
PKG=${SMOKE_PACKAGE:-org.nodetalk.app.debug}
ACTIVITY=org.nodetalk.app.MainActivity
HOST_PORT=${SMOKE_HOST_PORT:-47823}
DEVTOOLS_PORT=${SMOKE_DEVTOOLS_PORT:-9333}
NICK=smoke-pc
HELLO="smoke: hello from android"
WORK=${SMOKE_WORK:-$(mktemp -d)}
CLI_PID=

cleanup() {
	local status=$?
	if [ "$status" != 0 ]; then
		# Evidence for CI artifacts: the app's screen and logs.
		adb exec-out screencap -p >"$WORK/failure.png" 2>/dev/null || true
		adb logcat -d >"$WORK/logcat.txt" 2>/dev/null || true
		echo "smoke: failed; logs in $WORK" >&2
	fi
	[ -n "$CLI_PID" ] && kill "$CLI_PID" 2>/dev/null || true
	adb forward --remove "tcp:$HOST_PORT" 2>/dev/null || true
	adb forward --remove "tcp:$DEVTOOLS_PORT" 2>/dev/null || true
}
trap cleanup EXIT

echo "smoke: installing $APK"
adb install -r "$APK" >/dev/null
# No permission dialog over the UI (Android 13+).
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
adb shell am force-stop "$PKG"
adb shell am start -W -n "$PKG/$ACTIVITY" >/dev/null

PID=
for _ in $(seq 60); do
	PID=$(adb shell pidof "$PKG" | tr -d '\r') && [ -n "$PID" ] && break
	sleep 1
done
[ -n "$PID" ] || { echo "smoke: the app did not start" >&2; exit 1; }
echo "smoke: app running (pid $PID)"

adb forward "tcp:$DEVTOOLS_PORT" "localabstract:webview_devtools_remote_$PID" >/dev/null

# The UI half signals when the app is up; only then start the peer
# (one manual connect, which fails while nothing listens yet).
NO_PROXY='*' no_proxy='*' node scripts/android-smoke.mjs \
	"http://127.0.0.1:$DEVTOOLS_PORT" "$NICK" "$HELLO" "$WORK/ui-ready" &
UI_PID=$!
for _ in $(seq 120); do
	[ -s "$WORK/ui-ready" ] && break
	kill -0 "$UI_PID" 2>/dev/null || break
	sleep 1
done
APP_PORT=$(cat "$WORK/ui-ready" 2>/dev/null || true)
if [ -z "$APP_PORT" ]; then
	wait "$UI_PID" || true
	echo "smoke: the app never came up" >&2
	exit 1
fi
adb forward "tcp:$HOST_PORT" "tcp:$APP_PORT" >/dev/null

LAN=--no-lan
[ "${SMOKE_DISCOVERY:-0}" = 1 ] && LAN=
"$CLI" --data "$WORK/cli" --nick "$NICK" --listen 127.0.0.1:0 $LAN \
	--connect "127.0.0.1:$HOST_PORT" --auto-trust --echo \
	>"$WORK/cli.log" 2>"$WORK/cli.err" &
CLI_PID=$!

if ! wait "$UI_PID"; then
	echo "smoke: UI part failed" >&2
	tail -n 5 "$WORK/cli.err" >&2 || true
	exit 1
fi

echo "smoke: checking the host side"
if ! grep -q "\"body\":\"$HELLO\"" "$WORK/cli.log"; then
	echo "smoke: the host never got the hello" >&2
	tail -n 20 "$WORK/cli.err" >&2 || true
	exit 1
fi
echo "smoke: host got the hello and answered"

if [ "${SMOKE_DISCOVERY:-0}" = 1 ]; then
	if grep -q '"kind":"peer_discovered"' "$WORK/cli.log"; then
		echo "smoke: discovery: the host heard the app's announce"
	else
		echo "smoke: discovery: not observed (an emulator's NAT may drop broadcasts)"
	fi
fi

if adb logcat -d | grep -q "FATAL EXCEPTION.*$PKG\|Fatal signal.*$PKG"; then
	echo "smoke: the app crashed" >&2
	exit 1
fi
echo "smoke: passed"
