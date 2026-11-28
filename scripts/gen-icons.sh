#!/usr/bin/env bash
# Regenerates every raster icon from the master SVGs in assets/icon/
# (PRD FR-IC5). Never edit the generated PNG/ICO/ICNS files by hand.
#
# Usage: pnpm icons   (or: bash scripts/gen-icons.sh)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
src="$root/assets/icon"
out="$root/src-tauri/icons"
tauri() { (cd "$root" && pnpm --silent tauri "$@"); }

# App icon for all platforms (desktop, Android mipmaps, iOS set).
tauri icon "$src/app.svg" -o "$out"

# iOS is not a target platform.
rm -rf "$out/ios"

# Android adaptive icon: foreground from its own master (safe zone),
# solid accent background instead of the default white.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
tauri icon "$src/android-foreground.svg" -o "$tmp"
for dir in "$tmp"/android/mipmap-*dpi; do
    cp "$dir/ic_launcher_foreground.png" "$out/android/$(basename "$dir")/"
done
bg="$(grep -o 'fill="#[0-9A-Fa-f]\{6\}"' "$src/android-background.svg" | head -1 | cut -d'"' -f2)"
sed -i.bak "s|<color name=\"ic_launcher_background\">#[0-9A-Fa-f]*</color>|<color name=\"ic_launcher_background\">$bg</color>|" \
    "$out/android/values/ic_launcher_background.xml"
rm -f "$out/android/values/ic_launcher_background.xml.bak"

# The Android project (T-1101) uses the same resources.
res="$out/../gen/android/app/src/main/res"
if [[ -d "$res" ]]; then
    cp -r "$out"/android/mipmap-* "$res"/
    cp "$out/android/values/ic_launcher_background.xml" "$res/values/"
fi

# Tray icons (Windows/Linux, colored) and the macOS template glyph.
for state in normal unread dnd; do
    file="$src/tray.svg"
    [[ "$state" != normal ]] && file="$src/tray-$state.svg"
    tauri icon "$file" -o "$out/tray/$state" -p 16,24,32,64
done
tauri icon "$src/glyph.svg" -o "$out/tray/template" -p 16,32,64

# Favicon for running the UI in a browser during development.
cp "$src/app.svg" "$root/ui/static/favicon.svg"

echo "Icons regenerated in $out"
