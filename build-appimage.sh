#!/usr/bin/env bash
# Build the Linux release binary and package dist/Flemozi-x86_64.AppImage.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

TOOLS="$ROOT/dist/.appimage-tools"
WORKDIR="$ROOT/dist/.appimage-build"
APPDIR="$WORKDIR/Flemozi.AppDir"
OUT="$ROOT/dist/Flemozi-x86_64.AppImage"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
BIN="$TARGET_DIR/release/flemozi"

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "Missing required command: $1" >&2
    exit 1
  }
}

need cargo
need curl
need chmod
need mkdir
need mv
need rm
need cp

mkdir -p "$TOOLS" "$ROOT/dist"

fetch_tool() {
  local name="$1"
  local url="$2"
  local dest="$TOOLS/$name"
  if [[ ! -x "$dest" ]]; then
    echo "Downloading $name"
    curl -L --fail -o "$dest" "$url"
    chmod +x "$dest"
  fi
}

fetch_tool linuxdeploy-x86_64.AppImage \
  https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
fetch_tool appimagetool-x86_64.AppImage \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage

echo "Building release binary"
cargo build --release

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found: $BIN" >&2
  exit 1
fi

rm -rf "$WORKDIR"
mkdir -p "$APPDIR/usr/bin"

cat > "$WORKDIR/flemozi.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Flemozi
Comment=Emoji picker for the desktop
Exec=flemozi
Icon=flemozi
Categories=Utility;
Terminal=false
StartupNotify=false
EOF

cp "$ROOT/assets/logo.png" "$WORKDIR/flemozi.png"
cp "$BIN" "$APPDIR/usr/bin/flemozi"
chmod +x "$APPDIR/usr/bin/flemozi"

export APPIMAGE_EXTRACT_AND_RUN=1

"$TOOLS/linuxdeploy-x86_64.AppImage" \
  --appdir "$APPDIR" \
  --executable "$APPDIR/usr/bin/flemozi" \
  --desktop-file "$WORKDIR/flemozi.desktop" \
  --icon-file "$WORKDIR/flemozi.png"

# Write beside the destination, then replace it. Overwriting a running
# AppImage fails with "Text file busy".
TMP_OUT="$ROOT/dist/Flemozi-x86_64.AppImage.tmp"
rm -f "$TMP_OUT"
"$TOOLS/appimagetool-x86_64.AppImage" "$APPDIR" "$TMP_OUT"
mv -f "$TMP_OUT" "$OUT"

echo "Wrote $OUT"
