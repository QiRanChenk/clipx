#!/bin/zsh
# Build universal clipx.app (+ .dmg). Usage: scripts/bundle-macos.sh
set -euo pipefail
cd "$(dirname "$0")/.."
# universal binary (Apple silicon + Intel)
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
mkdir -p target/universal
lipo -create -output target/universal/clipx target/aarch64-apple-darwin/release/clipx target/x86_64-apple-darwin/release/clipx
BIN="target/universal/clipx"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
APP="dist/clipx.app"
rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/clipx"
[[ -f assets/clipx.icns ]] && cp assets/clipx.icns "$APP/Contents/Resources/clipx.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>clipx</string>
  <key>CFBundleDisplayName</key><string>clipx</string>
  <key>CFBundleIdentifier</key><string>app.clipx.clipx</string>
  <key>CFBundleExecutable</key><string>clipx</string>
  <key>CFBundleIconFile</key><string>clipx</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Sign with the local "clipx Local Signing" certificate when present: a stable
# signature keeps the Accessibility grant across updates. Otherwise ad-hoc.
IDENTITY=$(security find-identity -p codesigning 2>/dev/null | awk '/"clipx Local Signing"/ {print $2; exit}')
if [[ -n "$IDENTITY" ]]; then
  codesign --force --deep --identifier app.clipx.clipx --sign "$IDENTITY" "$APP"
  echo "signed with clipx Local Signing ($IDENTITY)"
else
  codesign --force --deep --sign - "$APP" 2>/dev/null || true
  echo "ad-hoc signed"
fi
rm -f dist/clipx-$VERSION.dmg
hdiutil create -volname clipx -srcfolder "$APP" -ov -format UDZO "dist/clipx-$VERSION.dmg" >/dev/null
echo "built $APP and dist/clipx-$VERSION.dmg"
