#!/bin/sh
# Installe VANADIUM NC dans le menu et le dock d'Ubuntu (icône + nom).
# À relancer si le dossier du projet change de place.
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="$DIR/target/release/vanadium-nc"
[ -x "$BIN" ] || (cd "$DIR" && cargo build --release)
ICONS="$HOME/.local/share/icons/hicolor"
for s in 48 128 256 512; do
  mkdir -p "$ICONS/${s}x${s}/apps"
done
cp "$DIR/assets/vanadium-icone-sombre.png" "$ICONS/512x512/apps/vanadium-nc.png"
mkdir -p "$ICONS/scalable/apps"
cp "$DIR/assets/vanadium-icone-sombre.svg" "$ICONS/scalable/apps/vanadium-nc.svg"
mkdir -p "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/vanadium-nc.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=VANADIUM NC
GenericName=Commande CNC
Comment=Commande CNC style industriel pour GRBL et grblHAL
Exec=$BIN
Path=$DIR
Icon=vanadium-nc
Terminal=false
Categories=Development;Engineering;
StartupWMClass=vanadium-nc
DESK
gtk-update-icon-cache -f -t "$ICONS" >/dev/null 2>&1 || true
update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
echo "VANADIUM NC installé : cherche « VANADIUM NC » dans les applications."
