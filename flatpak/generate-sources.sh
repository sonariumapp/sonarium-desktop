#!/usr/bin/env bash
# Generate offline Rust dependency manifest for the native GPUI Flatpak.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUTPUT_DIR="${1:-$SCRIPT_DIR}"
CARGO_GENERATOR_URL="https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/refs/heads/master/cargo/flatpak-cargo-generator.py"
CARGO_GENERATOR="$SCRIPT_DIR/.flatpak-cargo-generator.py"

PYTHON="${PYTHON:-python3}"
command -v "$PYTHON" >/dev/null || { echo "python3 is required" >&2; exit 1; }
if ! "$PYTHON" -c 'import aiohttp, tomlkit' >/dev/null 2>&1; then
  VENV="${XDG_CACHE_HOME:-$HOME/.cache}/sonarium-flatpak-python"
  [ -x "$VENV/bin/python" ] || "$PYTHON" -m venv "$VENV"
  "$VENV/bin/python" -c 'import aiohttp, tomlkit' >/dev/null 2>&1 || "$VENV/bin/pip" install --quiet aiohttp tomlkit
  PYTHON="$VENV/bin/python"
fi
if [ ! -f "$CARGO_GENERATOR" ]; then
  echo "Downloading flatpak-cargo-generator.py..."
  curl -fsSL "$CARGO_GENERATOR_URL" -o "$CARGO_GENERATOR"
fi
echo "Generating cargo-sources.json..."
"$PYTHON" "$CARGO_GENERATOR" "$REPO_ROOT/Cargo.lock" -o "$OUTPUT_DIR/cargo-sources.json"
echo "Generated: $OUTPUT_DIR/cargo-sources.json"
