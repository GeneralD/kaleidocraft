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
# Releases are signed with the project's certificate (SIGNING_IDENTITY, set in CI), so macOS keeps
# the privacy grants across versions. Without it the signature is ad-hoc and each build asks again.
codesign --force --deep --sign "${SIGNING_IDENTITY:--}" "$APP"
echo "Built: $PWD/$APP  (open it from Finder or: open \"$APP\")"
