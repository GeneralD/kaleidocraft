#!/bin/bash
# Builds "KaleidoCraft.app" next to this script. macOS only lists an app under
# Privacy & Security > Camera once it runs as a real app bundle with a usage description.
set -e
cd "$(dirname "$0")"
cargo build --release
APP="dist/KaleidoCraft.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/kaleidocraft "$APP/Contents/MacOS/kaleidocraft"
cp Info.plist "$APP/Contents/Info.plist"
cp assets/icon/KaleidoCraft.icns "$APP/Contents/Resources/"
# Ad-hoc signed under a fixed identifier and designated requirement, so later builds are expected
# (not guaranteed) to keep the privacy grants. Keep this in step with SIGNING_IDENTIFIER in src/bundle.rs.
codesign --force --deep --sign - --identifier io.github.generald.kaleidocraft -r='designated => identifier "io.github.generald.kaleidocraft"' "$APP"
echo "Built: $PWD/$APP  (open it from Finder or: open \"$APP\")"
