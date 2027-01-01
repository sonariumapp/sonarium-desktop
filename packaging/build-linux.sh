#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
BIN="${SONARIUM_BIN:-$REPO_ROOT/target/release/sonarium}"
DIST="${SONARIUM_DIST_DIR:-$REPO_ROOT/dist}"
ARCH="${ARCH:-x86_64}"
case "$ARCH" in
  x86_64|amd64) DEB_ARCH="amd64"; RPM_ARCH="x86_64" ;;
  aarch64|arm64) DEB_ARCH="arm64"; RPM_ARCH="aarch64" ;;
  *) echo "unsupported ARCH: $ARCH" >&2; exit 1 ;;
esac
DEB_VERSION="${VERSION//-/\~}"
RPM_VERSION="${VERSION//-/\~}"
DESKTOP="$REPO_ROOT/packaging/com.sonarium.desktop.desktop"
METAINFO="$REPO_ROOT/packaging/com.sonarium.desktop.metainfo.xml"
LICENSE_FILE="$REPO_ROOT/LICENSE"
APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage}"

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found at $BIN — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

mkdir -p "$DIST"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

install_icons() {
  local root="$1"
  for size in 32 64 128 256 512; do
    install -Dm644 "$REPO_ROOT/flatpak/icons/${size}x${size}.png" "$root/usr/share/icons/hicolor/${size}x${size}/apps/com.sonarium.desktop.png"
  done
  install -Dm644 "$REPO_ROOT/flatpak/icons/com.sonarium.desktop.svg" "$root/usr/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg"
}

# 0. Source tarball for source package recipes (AUR sonarium-desktop, ebuild, etc.)
if [[ "${SKIP_SOURCE_ARCHIVE:-0}" != "1" && -d "$REPO_ROOT/.git" ]] && command -v git >/dev/null 2>&1; then
  SOURCE_NAME="sonarium-desktop-${VERSION}.tar.gz"
  if git -C "$REPO_ROOT" archive --format=tar.gz --prefix="sonarium-desktop-${VERSION}/" -o "$DIST/$SOURCE_NAME" HEAD 2>/dev/null; then
    echo "Built $DIST/$SOURCE_NAME"
  else
    echo "Skipping source tarball: git archive failed" >&2
  fi
fi

# 1. Portable tar.gz bundle
TAR_NAME="Sonarium-${VERSION}-linux-${ARCH}.tar.gz"
TAR_STAGE="$WORK/sonarium-${VERSION}-linux-${ARCH}"
mkdir -p "$TAR_STAGE"
cp "$BIN" "$TAR_STAGE/sonarium"
cp "$DESKTOP" "$TAR_STAGE/com.sonarium.desktop.desktop"
cp "$METAINFO" "$TAR_STAGE/com.sonarium.desktop.metainfo.xml"
cp "$LICENSE_FILE" "$TAR_STAGE/LICENSE"
cp "$REPO_ROOT/flatpak/icons/512x512.png" "$TAR_STAGE/com.sonarium.desktop.png"
chmod +x "$TAR_STAGE/sonarium"
tar -C "$WORK" -czf "$DIST/$TAR_NAME" "sonarium-${VERSION}-linux-${ARCH}"
echo "Built $DIST/$TAR_NAME"

# 2. Debian / Ubuntu .deb package
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_NAME="sonarium_${DEB_VERSION}_${DEB_ARCH}.deb"
  DEB_STAGE="$WORK/deb"
  mkdir -p "$DEB_STAGE/DEBIAN" "$DEB_STAGE/usr/bin" "$DEB_STAGE/usr/share/applications" "$DEB_STAGE/usr/share/licenses/sonarium" "$DEB_STAGE/usr/share/metainfo"
  install -Dm755 "$BIN" "$DEB_STAGE/usr/bin/sonarium"
  install -Dm644 "$DESKTOP" "$DEB_STAGE/usr/share/applications/com.sonarium.desktop.desktop"
  install -Dm644 "$METAINFO" "$DEB_STAGE/usr/share/metainfo/com.sonarium.desktop.metainfo.xml"
  install -Dm644 "$LICENSE_FILE" "$DEB_STAGE/usr/share/licenses/sonarium/LICENSE"
  install_icons "$DEB_STAGE"
  cat > "$DEB_STAGE/DEBIAN/control" <<CONTROL
Package: sonarium
Version: ${DEB_VERSION}
Section: sound
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: Sonarium <https://github.com/sonariumapp>
Depends: libc6, libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libasound2 | libasound2t64, libvulkan1
Description: Native GPUI desktop music player
 Private, lightweight native Rust music player with local library playback,
 streaming, synced lyrics, 5-band DSP EQ, and playlists.
CONTROL
  dpkg-deb --root-owner-group --build "$DEB_STAGE" "$DIST/$DEB_NAME"
  echo "Built $DIST/$DEB_NAME"
fi

# 3. Fedora / openSUSE .rpm package
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$WORK/rpmbuild"
  mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  cp "$BIN" "$RPM_TOP/SOURCES/sonarium"
  cp "$DESKTOP" "$RPM_TOP/SOURCES/com.sonarium.desktop.desktop"
  cp "$METAINFO" "$RPM_TOP/SOURCES/com.sonarium.desktop.metainfo.xml"
  cp "$LICENSE_FILE" "$RPM_TOP/SOURCES/LICENSE"
  cp "$REPO_ROOT/flatpak/icons/512x512.png" "$RPM_TOP/SOURCES/com.sonarium.desktop.png"
  for size in 32 64 128 256; do cp "$REPO_ROOT/flatpak/icons/${size}x${size}.png" "$RPM_TOP/SOURCES/com.sonarium.desktop-${size}.png"; done
  cat > "$RPM_TOP/SPECS/sonarium.spec" <<SPEC
Name:           sonarium
Version:        ${RPM_VERSION}
Release:        1
Summary:        Native GPUI desktop music player
License:        AGPL-3.0-only
URL:            https://github.com/sonariumapp/sonarium-desktop
BuildArch:      ${RPM_ARCH}
AutoReqProv:    no
Requires:       alsa-lib, libxcb, libxkbcommon, libxkbcommon-x11, vulkan-loader, glibc

%description
Private, lightweight native Rust music player with local library playback,
streaming, synced lyrics, 5-band DSP EQ, and playlists.

%install
install -Dm755 %{_sourcedir}/sonarium %{buildroot}/usr/bin/sonarium
install -Dm644 %{_sourcedir}/com.sonarium.desktop.desktop %{buildroot}/usr/share/applications/com.sonarium.desktop.desktop
install -Dm644 %{_sourcedir}/com.sonarium.desktop.metainfo.xml %{buildroot}/usr/share/metainfo/com.sonarium.desktop.metainfo.xml
install -Dm644 %{_sourcedir}/LICENSE %{buildroot}/usr/share/licenses/sonarium/LICENSE
install -Dm644 %{_sourcedir}/com.sonarium.desktop.png %{buildroot}/usr/share/icons/hicolor/512x512/apps/com.sonarium.desktop.png
for size in 32 64 128 256; do
  install -Dm644 %{_sourcedir}/com.sonarium.desktop-\${size}.png %{buildroot}/usr/share/icons/hicolor/\${size}x\${size}/apps/com.sonarium.desktop.png
done

%files
/usr/bin/sonarium
/usr/share/applications/com.sonarium.desktop.desktop
/usr/share/metainfo/com.sonarium.desktop.metainfo.xml
/usr/share/licenses/sonarium/LICENSE
/usr/share/icons/hicolor/*/apps/com.sonarium.desktop.png
SPEC
  rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/sonarium.spec" >/dev/null
  cp "$RPM_TOP"/RPMS/"$RPM_ARCH"/*.rpm "$DIST/"
  echo "Built $(basename "$RPM_TOP"/RPMS/"$RPM_ARCH"/*.rpm)"
fi

# 4. AppImage bundle
APPIMAGE_TOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [[ -z "$APPIMAGE_TOOL" && "$ARCH" == "x86_64" ]] && command -v curl >/dev/null 2>&1; then
  APPIMAGE_TOOL="$WORK/appimagetool"
  echo "Downloading appimagetool…"
  curl -fsSL --retry 3 "$APPIMAGETOOL_URL" -o "$APPIMAGE_TOOL"
  chmod +x "$APPIMAGE_TOOL"
fi
if [[ -n "$APPIMAGE_TOOL" && -x "$APPIMAGE_TOOL" && "$ARCH" == "x86_64" ]]; then
  APPDIR="$WORK/Sonarium.AppDir"
  mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/licenses/sonarium"
  install -Dm755 "$BIN" "$APPDIR/usr/bin/sonarium"
  install -Dm644 "$DESKTOP" "$APPDIR/usr/share/applications/com.sonarium.desktop.desktop"
  install -Dm644 "$DESKTOP" "$APPDIR/com.sonarium.desktop.desktop"
  install -Dm644 "$METAINFO" "$APPDIR/usr/share/metainfo/com.sonarium.desktop.metainfo.xml"
  install -Dm644 "$LICENSE_FILE" "$APPDIR/usr/share/licenses/sonarium/LICENSE"
  install_icons "$APPDIR"
  install -Dm644 "$REPO_ROOT/flatpak/icons/512x512.png" "$APPDIR/com.sonarium.desktop.png"
  install -Dm644 "$REPO_ROOT/flatpak/icons/512x512.png" "$APPDIR/.DirIcon"
  cat > "$APPDIR/AppRun" <<'APPRUN'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/sonarium" "$@"
APPRUN
  chmod 0755 "$APPDIR/AppRun"
  APPIMAGE_NAME="Sonarium-${VERSION}-linux-${ARCH}.AppImage"
  ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE_TOOL" --no-appstream "$APPDIR" "$DIST/$APPIMAGE_NAME" >/dev/null
  chmod 0755 "$DIST/$APPIMAGE_NAME"
  echo "Built $DIST/$APPIMAGE_NAME"
else
  echo "Skipping AppImage: appimagetool unavailable for $ARCH" >&2
fi

# 5. OmniOS .omni package
SONARIUM_BIN="$BIN" SONARIUM_DIST_DIR="$DIST" ARCH="$ARCH" bash "$SCRIPT_DIR/build-omnios.sh" "$VERSION"

# 6. OmniPM native package
SONARIUM_BIN="$BIN" SONARIUM_DIST_DIR="$DIST" ARCH="$ARCH" bash "$SCRIPT_DIR/build-omnipm.sh" "$VERSION"

# 7. SHA-256 checksums
(cd "$DIST" && find . -maxdepth 1 -type f ! -name SHA256SUMS.txt -printf '%f\n' | sort | xargs -r sha256sum > SHA256SUMS.txt)
echo "Updated $DIST/SHA256SUMS.txt"
