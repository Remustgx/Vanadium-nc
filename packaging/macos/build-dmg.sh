#!/bin/sh
# Builds "VANADIUM NC.app" and its disk image (macOS only: sips, iconutil, hdiutil).
#   packaging/macos/build-dmg.sh <binary> <version>
# Writes vanadium-nc-<version>-macos-universal.dmg here: drag the app onto Applications.
set -e
BIN="$1"; VER="$2"
[ -x "$BIN" ] && [ -n "$VER" ] || { echo "usage: $0 <binary> <version>" >&2; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
T="$(mktemp -d)"
APP="$T/dmg/VANADIUM NC.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$BIN" "$APP/Contents/MacOS/vanadium-nc"

# icon: every size of the .icns from the 512 px PNG
SET="$T/vanadium-nc.iconset"
mkdir -p "$SET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$ROOT/assets/vanadium-icone-sombre.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2)); [ $d -le 512 ] && sips -z $d $d "$ROOT/assets/vanadium-icone-sombre.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$APP/Contents/Resources/vanadium-nc.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>VANADIUM NC</string>
  <key>CFBundleDisplayName</key><string>VANADIUM NC</string>
  <key>CFBundleIdentifier</key><string>io.github.remustgx.vanadium-nc</string>
  <key>CFBundleVersion</key><string>$VER</string>
  <key>CFBundleShortVersionString</key><string>$VER</string>
  <key>CFBundleExecutable</key><string>vanadium-nc</string>
  <key>CFBundleIconFile</key><string>vanadium-nc</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# ad-hoc signature: Apple Silicon refuses to run an unsigned binary at all
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

cp "$ROOT/packaging/INSTALL-macos.txt" "$T/dmg/INSTALL.txt"
ln -s /Applications "$T/dmg/Applications"
OUT="vanadium-nc-$VER-macos-universal.dmg"
rm -f "$OUT"
hdiutil create -volname "VANADIUM NC $VER" -srcfolder "$T/dmg" -ov -format UDZO "$OUT" >/dev/null
echo "$OUT"
