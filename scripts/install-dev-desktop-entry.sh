#!/usr/bin/env bash
# Registers a development desktop entry and icons for Sonarium.
#
# Wayland shells and taskbars resolve a window's icon through its app id
# (com.sonarium.desktop) and the matching desktop entry, not through the
# window icon. `tauri dev` never installs a desktop entry, so without this the
# dev window always gets a generic taskbar icon.
#
# Usage:
#   ./scripts/install-dev-desktop-entry.sh
#   SONARIUM_DEV_BIN=/path/to/binary ./scripts/install-dev-desktop-entry.sh
#
# Remove with:
#   rm ~/.local/share/applications/com.sonarium.desktop.desktop
#   rm -r ~/.local/share/icons/hicolor/*/apps/com.sonarium.desktop.png

set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
DEV_BIN="${SONARIUM_DEV_BIN:-$REPO_DIR/packages/player/src-tauri/target/debug/sonarium}"
ENTRY="$REPO_DIR/packages/player/src-tauri/resources/com.sonarium.desktop.desktop"

[ -f "$ENTRY" ] || {
  echo "missing desktop entry: $ENTRY" >&2
  exit 1
}

mkdir -p "$DATA_HOME/applications"
sed "s|^Exec=.*|Exec=$DEV_BIN %u|" "$ENTRY" \
  >"$DATA_HOME/applications/com.sonarium.desktop.desktop"

for size in 32 64 128 256 512; do
  src="$REPO_DIR/flatpak/icons/${size}x${size}.png"
  [ -f "$src" ] || continue
  dst="$DATA_HOME/icons/hicolor/${size}x${size}/apps"
  mkdir -p "$dst"
  install -m 0644 "$src" "$dst/com.sonarium.desktop.png"
done

command -v update-desktop-database >/dev/null 2>&1 &&
  update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 &&
  gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" >/dev/null 2>&1 || true

printf 'registered %s\n' "$DATA_HOME/applications/com.sonarium.desktop.desktop"
printf 'installed icons under %s/icons/hicolor\n' "$DATA_HOME"
