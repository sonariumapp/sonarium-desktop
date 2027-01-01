#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
BIN="${SONARIUM_BIN:-$REPO_ROOT/target/release/sonarium}"
DIST="${SONARIUM_DIST_DIR:-$REPO_ROOT/dist}"
ARCH="${ARCH:-x86_64}"
case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  *) echo "unsupported ARCH: $ARCH" >&2; exit 1 ;;
esac

if ! command -v python3 >/dev/null 2>&1; then
  echo "python3 is required to build .omni.tar.zst packages" >&2
  exit 1
fi

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found at $BIN — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

exec env PYTHONDONTWRITEBYTECODE=1 python3 "$SCRIPT_DIR/omnipm/build.py" \
  --repo-root "$REPO_ROOT" \
  --version "$VERSION" \
  --arch "$ARCH" \
  --bin "$BIN" \
  --dist "$DIST"
