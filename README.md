# sonarium

a desktop first music player. local files, downloads, playlists, lyrics, plugins.

for linux, windows and macos, built on the sonarium core.

## what it is

sonarium is a desktop music player built on the sonarium core. it uses the sonarium plugin and theme registries.

v1.0.0-beta.1 is the first public beta. it is packaged and released as AppImage, tar.gz, .deb, .rpm, Flatpak and Arch/AUR packages (AUR PKGBUILDs are in `aur/`). the repo also carries OmniOS `.omni` (OmniPM) recipes and builders in `packaging/omnios/` and `packaging/omnipm/`. snap is not supported.

## what it does

- downloads and offline playback; local file playback is inherited but the desktop folder picker and library index are still being wired
- queue, playlists, favorites, history and lyrics
- sonarium plugins and themes from the sonarium registries
- desktop player bar with a multi-column library and a collapsible queue
- 5-band eq, preamp, replaygain, limiter and crossfade, plus a dsp bypass (not a guaranteed bit-perfect output)
- sonarium jam remote control, mpris media controls and discord rich presence
- no telemetry, no accounts, no tracking; ad and tracker host blocklist in the http layer and stream proxy

## install

released as `v1.0.0-beta.1`. Linux packages: AppImage, tar.gz, .deb, .rpm, Flatpak, Arch/AUR (including [VAUR](https://github.com/bflycomputer/vaur)) and OmniOS `.omni` (OmniPM). use `SONARIUM_VERSION=1.0.0-beta.1 sh install.sh` for the AppImage, or see [docs/install.md](docs/install.md) and the [1.0.0-beta.1 release notes](docs/releases/1.0.0-beta.1.md).

snap is not supported. if you are moving off snap use [unsnap](https://github.com/popey/unsnap) / [ptrlow1/unsnap](https://github.com/ptrlow1/unsnap) / [robje/unsnap](https://github.com/robje/unsnap) to migrate to Flatpak.

## build

needs rust (stable), clang/lld and linux desktop dev libraries (wayland/x11, alsa, dbus, fontconfig, vulkan/gpu drivers).

build and test the native gpui shell:

```sh
cargo test --workspace
cargo build --release -p sonarium-gpui
```

package locally on linux (produces `.tar.gz`, `.deb`, `.rpm`, `.AppImage` and checksums in `dist/`; see also `packaging/build-flatpak.sh`, `packaging/build-omnios.sh`, `packaging/build-omnipm.sh` and `aur/`):

```sh
./packaging/build-linux.sh
```

install the local release build for the current user:

```sh
./packaging/install-linux.sh
```

on windows or macos, build directly with `cargo build --release -p sonarium-gpui`. (macos also has a manual-only `.github/workflows/build-macos.yml` workflow.)

## support
if you have problem, open issue

## status

- linux: native wayland and x11/xwayland with automatic fallback; tested on KDE Plasma 6
- windows: native shell builds, msi/nsis packaging and smtc are the target; not hardware-verified yet
- macos: not a focus
- 1.0.0-beta.1 is the first public beta; there is no stable release yet and some theme/layout polish issues remain

## license

sonarium desktop is licensed AGPL-3.0-only. the android app lives at [sonariumapp/sonarium](https://github.com/sonariumapp/sonarium).
