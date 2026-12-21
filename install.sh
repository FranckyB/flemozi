#!/usr/bin/env bash
# Build the Linux release binary and install it for the current user.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/512x512/apps"
BIN="$BIN_DIR/flemozi"
DESKTOP="$APP_DIR/dev.krtirtho.flemozi.desktop"
ICON="$ICON_DIR/flemozi.png"

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "Missing required command: $1" >&2
    exit 1
  }
}

need cargo
need install
need mkdir
need chmod

if [[ ! -f "$ROOT/.env" ]]; then
  echo "Warning: .env is missing, so GIF search will not have a Giphy key." >&2
fi

echo "Building release binary"
# Keep the release binary in this repo's target directory.
unset CARGO_TARGET_DIR
cargo build --release

SRC="$ROOT/target/release/flemozi"
if [[ ! -x "$SRC" ]]; then
  echo "Release binary not found: $SRC" >&2
  exit 1
fi

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

# Replace the binary beside itself. Copying over a running executable fails
# with "Text file busy".
TMP_BIN="$BIN_DIR/flemozi.tmp"
install -m 755 "$SRC" "$TMP_BIN"
mv -f "$TMP_BIN" "$BIN"

install -m 644 "$ROOT/assets/logo.png" "$ICON"

cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Flemozi
GenericName=Emoji Picker
Comment=Emoji picker for the desktop
Exec="$BIN"
Icon=flemozi
Terminal=false
Categories=Utility;
StartupNotify=false
EOF
chmod 644 "$DESKTOP"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed $BIN"
echo "Installed $DESKTOP"
echo "Installed $ICON"

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *)
    echo "Add $BIN_DIR to PATH to launch Flemozi from a terminal."
    ;;
esac
