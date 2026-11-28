#!/bin/sh
# Builds the AppImage of VANADIUM NC (one file, nothing to install).
#   packaging/linux/build-appimage.sh <binary> <version> <x86_64|aarch64> <appimagetool>
# Writes VANADIUM_NC-<version>-<arch>.AppImage here.
# appimagetool is downloaded by the release workflow (GitHub Actions), not by this script.
set -e
BIN="$1"; VER="$2"; ARCH="$3"; TOOL="$4"
[ -x "$BIN" ] && [ -n "$VER" ] && [ -n "$ARCH" ] && [ -x "$TOOL" ] || {
  echo "usage: $0 <binary> <version> <x86_64|aarch64> <appimagetool>" >&2; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
T="$(mktemp -d)"
A="$T/VANADIUM_NC.AppDir"
mkdir -p "$A/usr/bin" "$A/usr/share/applications" "$A/usr/share/icons/hicolor/512x512/apps"
install -m 755 "$BIN" "$A/usr/bin/vanadium-nc"
strip "$A/usr/bin/vanadium-nc" 2>/dev/null || true
install -m 644 "$HERE/vanadium-nc.desktop" "$A/vanadium-nc.desktop"
install -m 644 "$HERE/vanadium-nc.desktop" "$A/usr/share/applications/vanadium-nc.desktop"
install -m 644 "$ROOT/assets/vanadium-icone-sombre.png" "$A/vanadium-nc.png"
install -m 644 "$ROOT/assets/vanadium-icone-sombre.png" "$A/usr/share/icons/hicolor/512x512/apps/vanadium-nc.png"
ln -s vanadium-nc.png "$A/.DirIcon"
ln -s usr/bin/vanadium-nc "$A/AppRun"
OUT="VANADIUM_NC-$VER-$ARCH.AppImage"
# --appimage-extract-and-run: works without FUSE (CI runners, containers)
ARCH="$ARCH" "$TOOL" --appimage-extract-and-run --no-appstream "$A" "$OUT" >/dev/null
echo "$OUT"
