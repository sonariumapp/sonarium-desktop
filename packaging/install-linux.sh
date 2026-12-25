#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_SRC="$REPO_ROOT/target/release/sonarium"
BIN_DST="$HOME/.local/bin/sonarium"
ICON_DST="$HOME/.local/share/icons/hicolor/256x256/apps/sonarium.png"
DESKTOP_DST="$HOME/.local/share/applications/sonarium.desktop"

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Release binary not found at $BIN_SRC — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

mkdir -p "$(dirname "$BIN_DST")" "$(dirname "$ICON_DST")" "$(dirname "$DESKTOP_DST")"
cp "$BIN_SRC" "$BIN_DST"
cp "$SCRIPT_DIR/sonarium.png" "$ICON_DST"
sed "s|^Exec=sonarium$|Exec=$BIN_DST|" "$SCRIPT_DIR/sonarium.desktop" > "$DESKTOP_DST"
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Installed Sonarium to $BIN_DST and $DESKTOP_DST"
