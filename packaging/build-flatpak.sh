#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
ARCH="${ARCH:-x86_64}"
DIST="${SONARIUM_DIST_DIR:-$REPO_ROOT/dist}"
BUILD_DIR="${FLATPAK_BUILD_DIR:-$REPO_ROOT/build-flatpak}"
REPO_DIR="${FLATPAK_REPO_DIR:-$REPO_ROOT/build-flatpak-repo}"
"$REPO_ROOT/flatpak/generate-sources.sh" "$REPO_ROOT/flatpak"
if command -v flatpak-builder >/dev/null 2>&1; then
  BUILDER=(flatpak-builder)
else
  BUILDER=(flatpak run org.flatpak.Builder)
fi
"${BUILDER[@]}" --repo="$REPO_DIR" --force-clean --user --arch="$ARCH" "$BUILD_DIR" "$REPO_ROOT/flatpak/com.sonarium.desktop.yml"
mkdir -p "$DIST"
BUNDLE="$DIST/Sonarium-${VERSION}-linux-${ARCH}.flatpak"
flatpak build-bundle --arch="$ARCH" "$REPO_DIR" "$BUNDLE" com.sonarium.desktop
echo "Built $BUNDLE"
