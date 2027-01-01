#!/bin/sh
# sonarium desktop installer (linux)
#
#   curl -fsSL https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.sh | sh
#
# installs the appimage to ~/.local/bin and writes a desktop entry and icon.
# set SONARIUM_VERSION to pin a release (e.g. 1.0.0-beta.1), or leave it as
# latest to use the newest published release.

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

api_get() {
  curl -fsSL --proto '=https' --tlsv1.2 --retry 3 "$1"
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
  if ! json="$(api_get "$API/latest" 2>/dev/null)"; then
    # latest excludes prereleases; fall back to the newest release entry.
    json="$(api_get "$API?per_page=1" 2>/dev/null)" ||
      fail "no public sonarium desktop release found"
  fi
else
  tag="v${VERSION#v}"
  json="$(api_get "$API/tags/$tag" 2>/dev/null)" ||
    fail "release $tag not found"
fi

asset_url() {
  printf '%s' "$json" |
    grep -o '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]*"' |
    sed 's/.*"\(https[^"]*\)"/\1/' |
    grep -E "$1" |
    head -n 1
}

appimage="$(asset_url "Sonarium-.*-linux-${arch}\\.AppImage$" || true)"
[ -n "$appimage" ] || appimage="$(asset_url '\.AppImage$' || true)"
[ -n "$appimage" ] || fail "release has no AppImage asset. open the release page and install the package for your distro."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

name="$(basename "$appimage")"
printf 'downloading %s\n' "$name"
curl -fL --proto '=https' --tlsv1.2 --retry 3 -o "$tmp/$name" "$appimage"

verify_sha256_file() {
  file="$1"
  sums="$2"
  expected="$(awk -v n="$file" '$2 == n || $2 == ("*" n) {print $1; exit}' "$sums")"
  if [ -z "$expected" ]; then
    expected="$(awk 'NF == 1 {print $1; exit}' "$sums")"
  fi
  [ -n "$expected" ] || fail "checksum file has no entry for $file"

  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$tmp/$file" | cut -d' ' -f1)"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$tmp/$file" | cut -d' ' -f1)"
  else
    printf 'warning: no sha256 tool, skipping checksum\n' >&2
    return 0
  fi

  [ "$expected" = "$actual" ] || fail "sha256 mismatch for $file"
  printf 'verified sha256 for %s\n' "$file"
}

checksum_url="$(asset_url 'SHA256SUMS\.txt$' || true)"
if [ -n "$checksum_url" ]; then
  curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$tmp/SHA256SUMS.txt" "$checksum_url"
  verify_sha256_file "$name" "$tmp/SHA256SUMS.txt"
else
  checksum_url="$(asset_url "${name}\\.sha256$" || true)"
  if [ -n "$checksum_url" ]; then
    curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$tmp/$name.sha256" "$checksum_url"
    verify_sha256_file "$name" "$tmp/$name.sha256"
  else
    printf 'warning: release has no checksum file, skipping verification\n' >&2
  fi
fi

mkdir -p "$INSTALL_DIR"
install -m 0755 "$tmp/$name" "$INSTALL_DIR/sonarium"

if [ "${SONARIUM_NO_DESKTOP:-0}" != "1" ]; then
  mkdir -p "$DATA_HOME/applications" "$DATA_HOME/icons/hicolor/scalable/apps"
  icon_url="${SONARIUM_ICON_URL:-https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/flatpak/icons/com.sonarium.desktop.svg}"
  icon_path="$DATA_HOME/icons/hicolor/scalable/apps/com.sonarium.desktop.svg"
  if ! curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$icon_path" "$icon_url" 2>/dev/null; then
    rm -f "$icon_path"
    printf 'warning: could not download the icon\n' >&2
  fi

  cat >"$DATA_HOME/applications/com.sonarium.desktop.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Sonarium
GenericName=Music Player
Comment=Native GPUI desktop music player
Exec=$INSTALL_DIR/sonarium %u
Icon=com.sonarium.desktop
Terminal=false
Categories=AudioVideo;Audio;Player;Music;
Keywords=music;audio;player;streaming;playlist;lyrics;
StartupWMClass=com.sonarium.desktop
MimeType=x-scheme-handler/sonarium;
EOF

  command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true
fi

printf 'installed to %s\n' "$INSTALL_DIR/sonarium"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) printf 'add %s to PATH to run sonarium from a shell\n' "$INSTALL_DIR" ;;
esac
