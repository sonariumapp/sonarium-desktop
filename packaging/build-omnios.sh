#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
BIN="${SONARIUM_BIN:-$REPO_ROOT/target/release/sonarium}"
DIST="${SONARIUM_DIST_DIR:-$REPO_ROOT/dist}"
ARCH="${ARCH:-x86_64}"
if [[ "$ARCH" != "x86_64" ]]; then
  echo "unsupported ARCH: $ARCH (OmniOS packages target x86_64 only)" >&2
  exit 1
fi
DESKTOP="$REPO_ROOT/packaging/com.sonarium.desktop.desktop"
METAINFO="$REPO_ROOT/packaging/com.sonarium.desktop.metainfo.xml"
LICENSE_FILE="$REPO_ROOT/LICENSE"
DEPENDS="libxcb libxkbcommon libxkbcommon-x11 alsa-lib vulkan-icd-loader wayland mesa pipewire wireplumber"

if ! command -v zstd >/dev/null 2>&1; then
  echo "zstd is required to pack .omni archives" >&2
  exit 1
fi

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found at $BIN — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

mkdir -p "$DIST"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/root"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/metainfo" "$STAGE/usr/share/licenses/sonarium"
install -Dm755 "$BIN" "$STAGE/usr/bin/sonarium"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "$STAGE/usr/bin/sonarium" || true
fi
install -Dm644 "$DESKTOP" "$STAGE/usr/share/applications/com.sonarium.desktop.desktop"
install -Dm644 "$METAINFO" "$STAGE/usr/share/metainfo/com.sonarium.desktop.metainfo.xml"
install -Dm644 "$LICENSE_FILE" "$STAGE/usr/share/licenses/sonarium/LICENSE"
for size in 32 64 128 256 512; do
  install -Dm644 "$REPO_ROOT/flatpak/icons/${size}x${size}.png" "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/com.sonarium.desktop.png"
done
install -Dm644 "$REPO_ROOT/flatpak/icons/com.sonarium.desktop.svg" "$STAGE/usr/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg"

{
  echo "pkgname=sonarium-desktop"
  echo "pkgver=$VERSION"
  echo "arch=$ARCH"
  echo "description=Native GPUI desktop music player"
  for d in $DEPENDS; do echo "depends=$d"; done
} > "$STAGE/.PKGINFO"

cat > "$STAGE/.INSTALL" <<'INSTALL'
ensure_pipewire_alsa() {
  # OmniOS pipewire before commit 193a89e installed the ALSA plugin in
  # /usr/lib64/alsa-lib and configs in /usr/share/alsa/alsa.conf.d, which
  # alsa-lib did not load. Link them where alsa-lib looks so the default
  # PCM routes through PipeWire instead of the first raw HDMI device.
  if [ -d /usr/lib64/alsa-lib ] && [ ! -e /usr/lib/alsa-lib ] && [ ! -L /usr/lib/alsa-lib ]; then
    mkdir -p /usr/lib
    ln -sfn ../lib64/alsa-lib /usr/lib/alsa-lib
  fi
  if [ -d /usr/share/alsa/alsa.conf.d ]; then
    mkdir -p /etc/alsa/conf.d
    for conf in 50-pipewire.conf 99-pipewire-default.conf; do
      if [ -e "/usr/share/alsa/alsa.conf.d/$conf" ] && [ ! -e "/etc/alsa/conf.d/$conf" ] && [ ! -L "/etc/alsa/conf.d/$conf" ]; then
        ln -sfn "/usr/share/alsa/alsa.conf.d/$conf" "/etc/alsa/conf.d/$conf"
      fi
    done
  fi
}
post_install() {
  ensure_pipewire_alsa
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database /usr/share/applications 2>/dev/null || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
  fi
}
post_upgrade() { post_install "$@"; }
INSTALL
chmod 644 "$STAGE/.PKGINFO" "$STAGE/.INSTALL"

OUT="$DIST/sonarium-desktop-${VERSION}.omni"
( cd "$STAGE" && find . -mindepth 1 -print0 | LC_ALL=C sort -z | \
    tar --null --verbatim-files-from --no-recursion \
    --owner=0 --group=0 --numeric-owner \
    -I 'zstd -19 -T0 -q' -cf "$OUT" -T - )
echo "Built $OUT"
