#!/bin/bash
# Builds a universal EnterGuard.app and artifacts/EnterGuard-mac.zip (run on macOS).
set -euo pipefail
cd "$(dirname "$0")/.."
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  (cd rust && MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --locked --target "$target")
done
app=artifacts/EnterGuard.app
rm -rf artifacts && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/enter-guard" \
  rust/target/aarch64-apple-darwin/release/enter-guard rust/target/x86_64-apple-darwin/release/enter-guard
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
iconset="$(mktemp -d)/EnterGuard.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256; do
  sips -z "$size" "$size" assets/EnterGuard.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/EnterGuard.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/EnterGuard.icns"
# Ad-hoc signature only (no Developer ID / notarization).
codesign --force --sign - --identifier works.spa77.enterguard "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" artifacts/EnterGuard-mac.zip
