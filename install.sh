#!/bin/sh
# sonarium desktop installer (linux)
#
#   curl -fsSL https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.sh | sh
#
# the desktop port is not released yet, so this exits with a clear message
# until a public release with an AppImage exists.

set -eu

REPO="${SONARIUM_REPO:-sonariumapp/sonarium-desktop}"
VERSION="${SONARIUM_VERSION:-latest}"
INSTALL_DIR="${SONARIUM_INSTALL_DIR:-$HOME/.local/bin}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
API="https://api.github.com/repos/$REPO/releases"

fail() {
  printf 'sonarium: %s\n' "$1" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || fail "missing $1"
}

need curl
need uname

os="$(uname -s)"
[ "$os" = "Linux" ] || fail "this installer is for linux; on $os use the platform package"

arch="$(uname -m)"
case "$arch" in
  x86_64 | amd64) arch="x86_64" ;;
  aarch64 | arm64) arch="aarch64" ;;
  *) fail "unsupported architecture: $arch" ;;
esac

if [ "$VERSION" = "latest" ]; then
  release_url="$API/latest"
else
  release_url="$API/tags/v${VERSION#v}"
fi

json="$(curl -fsSL --proto '=https' --tlsv1.2 --retry 3 "$release_url" 2>/dev/null)" ||
  fail "no public sonarium desktop release found. the port is not released yet."

asset_url() {
  printf '%s' "$json" |
    grep -o '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]*"' |
    sed 's/.*"\(https[^"]*\)"/\1/' |
    grep "$1" |
    head -n 1
}

appimage="$(asset_url "AppImage" | grep -i "$arch" | head -n 1 || true)"
[ -n "$appimage" ] || appimage="$(asset_url '\.AppImage$' || true)"
[ -n "$appimage" ] || fail "release has no AppImage asset. open the release page and install the package for your distro."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

name="$(basename "$appimage")"
printf 'downloading %s\n' "$name"
curl -fL --proto '=https' --tlsv1.2 --retry 3 -o "$tmp/$name" "$appimage"

checksum_url="$(asset_url "${name}.sha256" || true)"
if [ -n "$checksum_url" ]; then
  curl -fsSL --proto '=https' --tlsv1.2 -o "$tmp/$name.sha256" "$checksum_url"
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$tmp" && sha256sum -c "$name.sha256")
  elif command -v shasum >/dev/null 2>&1; then
    expected="$(cut -d' ' -f1 "$tmp/$name.sha256")"
    actual="$(shasum -a 256 "$tmp/$name" | cut -d' ' -f1)"
    [ "$expected" = "$actual" ] || fail "sha256 mismatch"
  else
    printf 'warning: no sha256 tool, skipping checksum\n' >&2
  fi
fi

mkdir -p "$INSTALL_DIR"
install -m 0755 "$tmp/$name" "$INSTALL_DIR/sonarium"

if [ "${SONARIUM_NO_DESKTOP:-0}" != "1" ]; then
  mkdir -p "$DATA_HOME/applications" "$DATA_HOME/icons/hicolor/scalable/apps"
  icon_url="https://raw.githubusercontent.com/sonariumapp/sonariumapp.github.io/main/sonarium.svg"
  curl -fsSL --proto '=https' --tlsv1.2 -o "$DATA_HOME/icons/hicolor/scalable/apps/sonarium.svg" "$icon_url" ||
    printf 'warning: could not download the icon\n' >&2

  cat >"$DATA_HOME/applications/sonarium.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Sonarium
Comment=A mobile and desktop first music player
Exec=$INSTALL_DIR/sonarium %u
Icon=sonarium
Terminal=false
Categories=Audio;Music;Player;
StartupWMClass=Sonarium
EOF

  command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true
fi

printf 'installed to %s\n' "$INSTALL_DIR/sonarium"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) printf 'add %s to PATH to run sonarium from a shell\n' "$INSTALL_DIR" ;;
esac
