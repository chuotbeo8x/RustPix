#!/usr/bin/env bash
# Installs RustPix from a DMG into a temp folder, then checks that it compresses an image,
# opens its window and keeps its data outside the app bundle. Resets local RustPix settings.
set -euo pipefail

dmg="$1"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/dist/smoke"
work="$(mktemp -d)"
data="$HOME/Library/Application Support/com.rustpix.app"

if [[ -e "$data" && -z "${CI:-}" ]]; then
  echo "Refusing to run: $data already exists." >&2
  exit 1
fi

mkdir -p "$out"
hdiutil attach "$dmg" -nobrowse -readonly -mountpoint "$work/dmg"
cp -R "$work/dmg/RustPix.app" "$work/"
hdiutil detach "$work/dmg"

app="$work/RustPix.app"
bin="$app/Contents/MacOS/rustpix"
codesign --verify --deep --strict "$app"
test -s "$app/Contents/Resources/LICENSE"
test -s "$app/Contents/Resources/THIRD_PARTY_NOTICES.txt"
lipo "$bin" -verify_arch arm64 x86_64

echo "== Command line"
cp "$root/ui/logo.png" "$work/sample.png"
"$bin" optimize "$work/sample.png" --clean --format webp --output-dir "$work/out"
test -n "$(find "$work/out" -name '*.webp' -size +0)"

echo "== Window"
open -n "$app"
sleep 15
pgrep -f "$bin" >/dev/null || { echo "RustPix is not running" >&2; exit 1; }
screencapture -x "$out/window.png" || echo "No screenshot available"
test -s "$data/config.json"
test ! -e "$app/Contents/MacOS/config.json"
pkill -f "$bin"
echo "Smoke test passed."
