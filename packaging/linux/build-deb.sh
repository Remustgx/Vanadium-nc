#!/bin/sh
# Builds the Debian / Ubuntu / Raspberry Pi OS package of VANADIUM NC.
#   packaging/linux/build-deb.sh <binary> <version> [arch]
# arch: amd64 (default) or arm64. Writes vanadium-nc_<version>_<arch>.deb here.
# Installs: /usr/bin/vanadium-nc, the menu entry and the icons.
set -e
BIN="$1"; VER="$2"; ARCH="${3:-amd64}"
[ -x "$BIN" ] && [ -n "$VER" ] || { echo "usage: $0 <binary> <version> [amd64|arm64]" >&2; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
PKG="vanadium-nc_${VER}_${ARCH}"
W="$(mktemp -d)/$PKG"
mkdir -p "$W/DEBIAN" "$W/usr/bin" "$W/usr/share/applications" "$W/usr/share/doc/vanadium-nc"
install -m 755 "$BIN" "$W/usr/bin/vanadium-nc"
strip "$W/usr/bin/vanadium-nc" 2>/dev/null || true
install -m 644 "$HERE/vanadium-nc.desktop" "$W/usr/share/applications/vanadium-nc.desktop"
for s in 48 64 128 256 512; do
  d="$W/usr/share/icons/hicolor/${s}x${s}/apps"; mkdir -p "$d"
  python3 -c "from PIL import Image; Image.open('$ROOT/assets/vanadium-icone-sombre.png').resize(($s,$s), Image.LANCZOS).save('$d/vanadium-nc.png')" 2>/dev/null \
    || cp "$ROOT/assets/vanadium-icone-sombre.png" "$d/vanadium-nc.png"
done
mkdir -p "$W/usr/share/icons/hicolor/scalable/apps"
install -m 644 "$ROOT/assets/vanadium-icone-sombre.svg" "$W/usr/share/icons/hicolor/scalable/apps/vanadium-nc.svg"
install -m 644 "$ROOT/LICENSE" "$W/usr/share/doc/vanadium-nc/copyright"
# no group-writable files (the build umask may be 002)
chmod -R u=rwX,go=rX "$W"
SIZE="$(du -sk "$W/usr" | cut -f1)"
cat > "$W/DEBIAN/control" <<CTRL
Package: vanadium-nc
Version: $VER
Architecture: $ARCH
Maintainer: VANADIUM NC <https://github.com/Remustgx/Vanadium-nc>
Installed-Size: $SIZE
Depends: libc6 (>= 2.35), libudev1, libgl1 | libegl1, curl, pkexec | policykit-1
Recommends: libxkbcommon0, libwayland-client0 | libx11-6
Section: electronics
Priority: optional
Homepage: https://github.com/Remustgx/Vanadium-nc
Description: industrial-style CNC control for GRBL, grblHAL and the GRBL family
 Touch-screen milling machine control inspired by industrial machining
 centers: MEMORY, MDI, JOG with handwheel, work offsets, tool table,
 probing, program restart, simulators. Up to 6 axes (X Y Z A B C).
CTRL
# menu and icons refreshed; serial port access is a group of the user (not done here)
cat > "$W/DEBIAN/postinst" <<'POST'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
echo "VANADIUM NC : pour le port série, une fois : sudo usermod -aG dialout \$USER (puis se reconnecter)"
POST
cp "$W/DEBIAN/postinst" "$W/DEBIAN/postrm"
sed -i '/echo /d' "$W/DEBIAN/postrm"
chmod 755 "$W/DEBIAN/postinst" "$W/DEBIAN/postrm"
fakeroot dpkg-deb --build --root-owner-group "$W" "$PKG.deb" >/dev/null 2>&1 || dpkg-deb --build --root-owner-group "$W" "$PKG.deb"
echo "$PKG.deb"
