#!/bin/bash
# Builds Clickity-macos-universal.dmg from a universal binary.
# Usage: installer/macos/build-dmg.sh <universal-binary> <version> [icon.icns]
set -euo pipefail
BIN="$1"; VERSION="$2"; ICNS="${3:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$PWD/Clickity-macos-universal.dmg"
STAGE="$(mktemp -d)"
APP="$STAGE/dmg/Clickity.app"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# The signed binary itself is the bundle executable (CFBundleExecutable in
# Info.plist). A shell-script entry point muddles TCC identity: the
# Accessibility grant in System Settings then never matches the process
# that actually creates the event tap, so the tap stays dead.
cp "$BIN" "$APP/Contents/MacOS/Clickity"
chmod 755 "$APP/Contents/MacOS/"*
sed "s/@VERSION@/$VERSION/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"
[ -n "$ICNS" ] && [ -f "$ICNS" ] && cp "$ICNS" "$APP/Contents/Resources/Clickity.icns"

# Apple Silicon refuses unsigned code, and lipo drops the signature, so sign ad hoc.
codesign --force --deep --sign - "$APP"

ln -s /Applications "$STAGE/dmg/Applications"
rm -f "$OUT"
hdiutil create -volname "Clickity" -srcfolder "$STAGE/dmg" -ov -format UDZO "$OUT"
echo "Built $OUT"
