# sonarium

a desktop first music player. local files, downloads, playlists, lyrics, plugins.

for linux, windows and macos, built on the nuclear backend.

## what it is

sonarium is a desktop music player built on the nuclear backend. it uses the sonarium plugin and theme registries.

it is an early port. the code is here, but it is not packaged and not released. the android app is the current release.

## what it does

- downloads and offline playback; local file playback is inherited but the desktop folder picker and library index are still being wired
- queue, playlists, favorites, history and lyrics
- sonarium plugins and themes from the sonarium registries
- desktop player bar with a multi-column library and a collapsible queue
- 5-band eq, preamp, replaygain, limiter and crossfade, plus a dsp bypass (not a guaranteed bit-perfect output)
- sonarium jam remote control, mpris media controls and discord rich presence
- no telemetry, no accounts, no tracking; ad and tracker host blocklist in the http layer and stream proxy

## install

not released. there is no download and no supported package yet.

`install.sh` (linux) and `install.ps1` (windows) exist for the first release, but they stop until a public release asset exists. see [docs/install.md](docs/install.md).

## build

needs rust (stable), clang/lld and linux desktop dev libraries (wayland/x11, alsa, dbus, fontconfig, vulkan/gpu drivers).

build and test the native gpui shell:

```sh
cargo test --workspace
cargo build --release -p sonarium-gpui
```

package locally on linux (produces `.tar.gz`, `.deb`, `.rpm` and `SHA256SUMS.txt` in `dist/`):

```sh
./packaging/build-linux.sh
```

install the local release build for the current user:

```sh
./packaging/install-linux.sh
```

on windows or macos, build directly with `cargo build --release -p sonarium-gpui`. (macos also has a manual-only `.github/workflows/build-macos.yml` workflow.)

## status

- linux: wayland, x11 and xwayland are the target; not hardware-verified yet
- windows: webview2, msi/nsis and smtc are the target; not hardware-verified yet
- macos: inherited from nuclear, not a focus
- no stable release, no update channel and no signed desktop artifacts yet

## attribution

sonarium desktop is based on [nuclear](https://github.com/nukeop/nuclear), copyright nukeop and nuclear contributors, licensed AGPL-3.0-only. sonarium changes stay AGPL-3.0-only. the android app lives at [sonariumapp/sonarium](https://github.com/sonariumapp/sonarium).
