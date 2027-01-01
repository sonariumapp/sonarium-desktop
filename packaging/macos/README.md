# macos packaging

native GPUI build of Sonarium Desktop for macOS (arm64 and x64).

## requirements

- macOS 11 or newer
- Xcode Command Line Tools (`xcode-select --install`): provides the linker,
  SDK, `codesign`, `sips`, `iconutil`, `ditto` and `hdiutil`
- Rust 1.87 or newer (`rustup` or Homebrew rust)
- optional: the opposite rust target for cross-compiling
  (`rustup target add x86_64-apple-darwin` or `aarch64-apple-darwin`)

the build script uses the existing release binary if `SONARIUM_BIN` points at
one, otherwise it runs `cargo build --release --locked -p sonarium-gpui`.

## build

```sh
./packaging/macos/build-macos.sh
```

pass a version explicitly if needed:

```sh
./packaging/macos/build-macos.sh 1.0.0-beta.1
```

cross-compile for a specific architecture:

```sh
TARGET=x86_64-apple-darwin ./packaging/macos/build-macos.sh
TARGET=aarch64-apple-darwin ./packaging/macos/build-macos.sh
```

outputs in `dist/` (override with `SONARIUM_DIST_DIR`):

- `Sonarium-<version>-macOS-<arch>.zip` - app bundle archive
- `Sonarium-<version>-macOS-<arch>.dmg` - disk image (when `hdiutil` exists)
- `Sonarium-<version>-macOS-<arch>.sha256` - checksum for the produced artifacts

`<arch>` is `arm64` on Apple Silicon and `x64` on Intel.

## bundle layout

```
Sonarium.app/
  Contents/
    Info.plist
    MacOS/sonarium
    Resources/sonarium.icns
    Resources/LICENSE
```

- bundle id: `com.sonarium.desktop`
- bundle name: `Sonarium`
- version: `CFBundleShortVersionString` uses the numeric release (e.g. `1.0.0`),
  `SonariumVersion` keeps the full cargo version (e.g. `1.0.0-beta.1`)
- icon: generated from `flatpak/icons/512x512.png` with `sips` and `iconutil`;
  falls back to the png if icon generation tools are unavailable

## install

```sh
unzip Sonarium-<version>-macOS-<arch>.zip
mv Sonarium.app /Applications/
open /Applications/Sonarium.app
```

or mount the dmg and drag `Sonarium.app` into `/Applications`.

the bundle is ad-hoc signed only, not Developer ID signed or notarized. on first
launch macOS Gatekeeper may block it; allow it from System Settings > Privacy
& Security, or remove the quarantine flag on a locally built copy:

```sh
xattr -dr com.apple.quarantine /Applications/Sonarium.app
```

## notes for macos

- MPRIS is Linux-only; the non-Linux `MprisHandle` is a no-op
- audio output uses CPAL/CoreAudio through rodio
- file dialogs use `osascript` (`choose folder` / `choose file`)
- yt-dlp downloads the `yt-dlp_macos.zip` release binary
- Discord IPC discovers `$TMPDIR` and `/tmp` sockets
- app data lives under `~/Library/Application Support/Sonarium`; legacy desktop
  data import checks `~/Library/Application Support/com.sonarium.desktop`
