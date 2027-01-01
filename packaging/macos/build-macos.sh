#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
VERSION="${1:-$(grep -m1 '^version' "$REPO_ROOT/apps/sonarium-gpui/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')}"
BASE_VERSION="${VERSION%%-*}"
DIST="${SONARIUM_DIST_DIR:-$REPO_ROOT/dist}"
BUNDLE_ID="com.sonarium.desktop"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "build-macos.sh must run on macOS" >&2
  exit 1
fi

case "${TARGET:-}" in
  "")
    case "$(uname -m)" in
      arm64) ARCH="arm64" ;;
      x86_64) ARCH="x64" ;;
      *) echo "unsupported host arch: $(uname -m)" >&2; exit 1 ;;
    esac
    BIN="${SONARIUM_BIN:-$REPO_ROOT/target/release/sonarium}"
    ;;
  aarch64-apple-darwin)
    ARCH="arm64"
    BIN="${SONARIUM_BIN:-$REPO_ROOT/target/aarch64-apple-darwin/release/sonarium}"
    ;;
  x86_64-apple-darwin)
    ARCH="x64"
    BIN="${SONARIUM_BIN:-$REPO_ROOT/target/x86_64-apple-darwin/release/sonarium}"
    ;;
  *)
    echo "unsupported TARGET: $TARGET" >&2
    exit 1
    ;;
esac

if [[ -z "${SONARIUM_BIN:-}" ]]; then
  echo "Building sonarium-gpui $VERSION release binary"
  if [[ -n "${TARGET:-}" ]]; then
    cargo build --release --locked --manifest-path "$REPO_ROOT/Cargo.toml" \
      -p sonarium-gpui --target "$TARGET"
  else
    cargo build --release --locked --manifest-path "$REPO_ROOT/Cargo.toml" \
      -p sonarium-gpui
  fi
fi

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found at $BIN" >&2
  exit 1
fi

mkdir -p "$DIST"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

APP="$WORK/Sonarium.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$BIN" "$APP/Contents/MacOS/sonarium"

ICON_KEY=""
SOURCE_ICON="$REPO_ROOT/flatpak/icons/512x512.png"
if [[ -f "$SOURCE_ICON" ]]; then
  if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
    ICONSET="$WORK/sonarium.iconset"
    mkdir -p "$ICONSET"
    for spec in \
      "16 icon_16x16.png" \
      "32 icon_16x16@2x.png" \
      "32 icon_32x32.png" \
      "64 icon_32x32@2x.png" \
      "128 icon_128x128.png" \
      "256 icon_128x128@2x.png" \
      "256 icon_256x256.png" \
      "512 icon_256x256@2x.png" \
      "512 icon_512x512.png" \
      "1024 icon_512x512@2x.png"; do
      size="${spec%% *}"
      name="${spec#* }"
      sips -z "$size" "$size" "$SOURCE_ICON" --out "$ICONSET/$name" >/dev/null
    done
    if iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/sonarium.icns"; then
      ICON_KEY="<key>CFBundleIconFile</key><string>sonarium.icns</string>"
    fi
  fi
  if [[ -z "$ICON_KEY" ]]; then
    cp "$SOURCE_ICON" "$APP/Contents/Resources/sonarium.png"
    ICON_KEY="<key>CFBundleIconFile</key><string>sonarium.png</string>"
  fi
fi

cp "$REPO_ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>sonarium</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Sonarium</string>
  <key>CFBundleDisplayName</key><string>Sonarium</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${BASE_VERSION}</string>
  <key>CFBundleVersion</key><string>${BASE_VERSION}</string>
  <key>SonariumVersion</key><string>${VERSION}</string>
  ${ICON_KEY}
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSDownloadsFolderUsageDescription</key><string>Sonarium saves downloaded music and backups to your Downloads folder.</string>
  <key>NSDocumentsFolderUsageDescription</key><string>Sonarium imports music and backups from your Documents folder.</string>
  <key>NSDesktopFolderUsageDescription</key><string>Sonarium imports music from your Desktop folder.</string>
</dict>
</plist>
EOF

if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP"
fi

APP_NAME="Sonarium-${VERSION}-macOS-${ARCH}"
ZIP_PATH="$DIST/${APP_NAME}.zip"
rm -f "$ZIP_PATH"
if command -v ditto >/dev/null 2>&1; then
  ditto -c -k --keepParent "$APP" "$ZIP_PATH"
else
  (cd "$WORK" && zip -qry "$ZIP_PATH" "Sonarium.app")
fi
echo "Built $ZIP_PATH"

if command -v hdiutil >/dev/null 2>&1; then
  DMG_PATH="$DIST/${APP_NAME}.dmg"
  rm -f "$DMG_PATH"
  hdiutil create -volname "Sonarium" -srcfolder "$APP" -ov -format UDZO "$DMG_PATH" >/dev/null
  echo "Built $DMG_PATH"
else
  echo "Skipping dmg: hdiutil unavailable" >&2
fi

(
  cd "$DIST"
  for file in "${APP_NAME}.zip" "${APP_NAME}.dmg"; do
    if [[ -f "$file" ]]; then
      shasum -a 256 "$file"
    fi
  done > "${APP_NAME}.sha256"
)
echo "Wrote $DIST/${APP_NAME}.sha256"
