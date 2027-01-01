#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_SRC="$REPO_ROOT/target/release/sonarium"
BIN_DST="$HOME/.local/bin/sonarium"
ICON_DIR="$HOME/.local/share/icons/hicolor"
APPS_DIR="$HOME/.local/share/applications"
DESKTOP_DST="$APPS_DIR/com.sonarium.desktop.desktop"
META_DIR="$HOME/.local/share/metainfo"

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Release binary not found at $BIN_SRC — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

mkdir -p "$(dirname "$BIN_DST")" "$APPS_DIR" "$META_DIR"
cp "$BIN_SRC" "$BIN_DST"
for size in 32 64 128 256 512; do
  mkdir -p "$ICON_DIR/${size}x${size}/apps"
  cp "$REPO_ROOT/flatpak/icons/${size}x${size}.png" "$ICON_DIR/${size}x${size}/apps/com.sonarium.desktop.png"
done
mkdir -p "$ICON_DIR/scalable/apps"
cp "$REPO_ROOT/flatpak/icons/com.sonarium.desktop.svg" "$ICON_DIR/scalable/apps/com.sonarium.desktop.svg"
sed "s|^Exec=sonarium|Exec=$BIN_DST|" "$REPO_ROOT/packaging/com.sonarium.desktop.desktop" > "$DESKTOP_DST"
cp "$REPO_ROOT/packaging/com.sonarium.desktop.metainfo.xml" "$META_DIR/com.sonarium.desktop.metainfo.xml"
gtk-update-icon-cache -f -t "$ICON_DIR" 2>/dev/null || true
update-desktop-database "$APPS_DIR" 2>/dev/null || true
echo "Installed Sonarium to $BIN_DST and $DESKTOP_DST"
