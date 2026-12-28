#!/usr/bin/env bash
# Builds one RustPix app for Apple silicon and Intel, with license texts inside, and packs it
# into dist/RustPix-macOS-universal.dmg. Needs Rust, Xcode Command Line Tools and Node.js.
set -euo pipefail

cd "$(dirname "$0")/.."
root="$PWD"
target="universal-apple-darwin"
bundles="${CARGO_TARGET_DIR:-src-tauri/target}/$target/release/bundle"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
mkdir -p dist
rm -rf "$bundles/dmg"

# Both processor types use the same libraries, so one list covers the universal app.
node scripts/generate-notices.mjs dist/THIRD_PARTY_NOTICES.txt aarch64-apple-darwin

npx --yes @tauri-apps/cli@2.13.1 build --target "$target" --bundles app,dmg --config "{
  \"bundle\": { \"macOS\": { \"files\": {
    \"Resources/LICENSE\": \"$root/LICENSE\",
    \"Resources/THIRD_PARTY_NOTICES.txt\": \"$root/dist/THIRD_PARTY_NOTICES.txt\"
  } } }
}" -- --locked

cp "$bundles"/dmg/*.dmg dist/RustPix-macOS-universal.dmg
(cd dist && shasum -a 256 RustPix-macOS-universal.dmg > SHA256SUMS-macOS.txt)
echo "[OK] dist/RustPix-macOS-universal.dmg"
