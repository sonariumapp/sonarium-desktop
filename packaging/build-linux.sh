#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
BIN="$REPO_ROOT/target/release/sonarium"
DIST="$REPO_ROOT/dist"
ARCH="x86_64"
DEB_ARCH="amd64"

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found at $BIN — run: cargo build --release -p sonarium-gpui" >&2
  exit 1
fi

mkdir -p "$DIST"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# 1. Portable tar.gz bundle
TAR_NAME="sonarium-${VERSION}-linux-${ARCH}.tar.gz"
TAR_STAGE="$WORK/sonarium-${VERSION}-linux-${ARCH}"
mkdir -p "$TAR_STAGE"
cp "$BIN" "$TAR_STAGE/sonarium"
cp "$SCRIPT_DIR/sonarium.png" "$TAR_STAGE/sonarium.png"
cp "$SCRIPT_DIR/sonarium.desktop" "$TAR_STAGE/sonarium.desktop"
cp "$SCRIPT_DIR/install-linux.sh" "$TAR_STAGE/install-linux.sh"
chmod +x "$TAR_STAGE/sonarium" "$TAR_STAGE/install-linux.sh"
tar -C "$WORK" -czf "$DIST/$TAR_NAME" "sonarium-${VERSION}-linux-${ARCH}"
echo "Built $DIST/$TAR_NAME"

# 2. Debian / Ubuntu .deb package
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_NAME="sonarium_${VERSION}_${DEB_ARCH}.deb"
  DEB_STAGE="$WORK/deb"
  mkdir -p "$DEB_STAGE/DEBIAN" \
           "$DEB_STAGE/usr/bin" \
           "$DEB_STAGE/usr/share/applications" \
           "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps"
  cp "$BIN" "$DEB_STAGE/usr/bin/sonarium"
  chmod 0755 "$DEB_STAGE/usr/bin/sonarium"
  cp "$SCRIPT_DIR/sonarium.desktop" "$DEB_STAGE/usr/share/applications/sonarium.desktop"
  cp "$SCRIPT_DIR/sonarium.png" "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps/sonarium.png"
  cat > "$DEB_STAGE/DEBIAN/control" <<EOF
Package: sonarium
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: Sonarium <https://github.com/sonariumapp>
Description: Native GPUI desktop music player
 Private, lightweight native Rust music player with local library playback,
 YouTube and Archive.org streaming, synced lyrics, 5-band DSP EQ, and playlists.
EOF
  dpkg-deb --root-owner-group --build "$DEB_STAGE" "$DIST/$DEB_NAME"
  echo "Built $DIST/$DEB_NAME"
fi

# 3. Fedora / openSUSE .rpm package
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$WORK/rpmbuild"
  mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  cp "$BIN" "$RPM_TOP/SOURCES/sonarium"
  cp "$SCRIPT_DIR/sonarium.desktop" "$RPM_TOP/SOURCES/sonarium.desktop"
  cp "$SCRIPT_DIR/sonarium.png" "$RPM_TOP/SOURCES/sonarium.png"
  cat > "$RPM_TOP/SPECS/sonarium.spec" <<EOF
Name:           sonarium
Version:        ${VERSION}
Release:        1
Summary:        Native GPUI desktop music player
License:        AGPL-3.0-only
URL:            https://github.com/sonariumapp/sonarium-desktop
BuildArch:      ${ARCH}
AutoReqProv:    no

%description
Private, lightweight native Rust music player with local library playback,
YouTube and Archive.org streaming, synced lyrics, 5-band DSP EQ, and playlists.

%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/256x256/apps
install -m 0755 %{_sourcedir}/sonarium %{buildroot}/usr/bin/sonarium
install -m 0644 %{_sourcedir}/sonarium.desktop %{buildroot}/usr/share/applications/sonarium.desktop
install -m 0644 %{_sourcedir}/sonarium.png %{buildroot}/usr/share/icons/hicolor/256x256/apps/sonarium.png

%files
/usr/bin/sonarium
/usr/share/applications/sonarium.desktop
/usr/share/icons/hicolor/256x256/apps/sonarium.png
EOF
  rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/sonarium.spec" >/dev/null
  cp "$RPM_TOP"/RPMS/"$ARCH"/*.rpm "$DIST/"
  echo "Built $(basename "$RPM_TOP"/RPMS/"$ARCH"/*.rpm)"
fi

# 4. AppImage bundle
APPIMAGE_TOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [[ -n "$APPIMAGE_TOOL" && -x "$APPIMAGE_TOOL" ]]; then
  APPDIR="$WORK/Sonarium.AppDir"
  mkdir -p "$APPDIR/usr/bin" \
           "$APPDIR/usr/share/applications" \
           "$APPDIR/usr/share/icons/hicolor/256x256/apps"
  cp "$BIN" "$APPDIR/usr/bin/sonarium"
  chmod 0755 "$APPDIR/usr/bin/sonarium"
  cp "$SCRIPT_DIR/sonarium.desktop" "$APPDIR/usr/share/applications/sonarium.desktop"
  cp "$SCRIPT_DIR/sonarium.desktop" "$APPDIR/sonarium.desktop"
  cp "$SCRIPT_DIR/sonarium.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/sonarium.png"
  cp "$SCRIPT_DIR/sonarium.png" "$APPDIR/sonarium.png"
  cp "$SCRIPT_DIR/sonarium.png" "$APPDIR/.DirIcon"
  cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/sonarium" "$@"
EOF
  chmod 0755 "$APPDIR/AppRun"
  APPIMAGE_NAME="Sonarium-${VERSION}-${ARCH}.AppImage"
  ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE_TOOL" "$APPDIR" "$DIST/$APPIMAGE_NAME" >/dev/null
  chmod 0755 "$DIST/$APPIMAGE_NAME"
  echo "Built $DIST/$APPIMAGE_NAME"
fi

# 5. SHA-256 checksums
(cd "$DIST" && sha256sum sonarium* Sonarium* 2>/dev/null > SHA256SUMS.txt)
echo "Updated $DIST/SHA256SUMS.txt"
