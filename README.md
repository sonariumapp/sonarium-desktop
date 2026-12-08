<div align="center">
  <img src="assets/sonarium-desktop-banner.png" width="720" alt="Sonarium Desktop" />
  <p>a mobile and desktop first music player. local files, downloads, playlists, lyrics, plugins.</p>
  <p>desktop edition for linux, windows and macos, built on the nuclear backend.</p>
</div>

## what it is

sonarium desktop is the desktop edition of [sonarium](https://github.com/sonariumapp/sonarium). same product, same plugin and theme ecosystem, a desktop shell instead of a phone shell.

it is an early port. the code is here, but it is not packaged and not released. the android app is the current release.

## what it does

- local files, downloads and offline playback
- queue, playlists, favorites, history and lyrics
- sonarium plugins and themes from the sonarium registries
- desktop player bar with a multi-column library and a collapsible queue
- 5-band eq, preamp, replaygain, limiter, crossfade and a bit-perfect bypass
- sonarium jam remote control, mpris media controls and discord rich presence
- no telemetry, no accounts, no tracking; ad and tracker host blocklist in the http layer and stream proxy

## install

not released. there is no download and no supported package yet.

`install.sh` (linux) and `install.ps1` (windows) exist for the first release, but they stop until a public release asset exists. see [docs/install.md](docs/install.md).

## build

needs node 24+, pnpm 12, rust and the linux desktop libraries (webkitgtk 4.1, gtk3, libayatana-appindicator, librsvg, gstreamer).

with nix:

```sh
nix develop
corepack pnpm install
corepack pnpm tauri dev
```

without nix:

```sh
corepack pnpm install
corepack pnpm tauri build
```

packaging and platform notes live in [docs/platform-support.md](docs/platform-support.md) and [docs/nix.md](docs/nix.md).

## status

- linux: wayland, x11 and xwayland are the target; not hardware-verified yet
- windows: webview2, msi/nsis and smtc are the target; not hardware-verified yet
- macos: inherited from nuclear, not a focus
- no stable release, no update channel and no signed desktop artifacts yet

## attribution

sonarium desktop is based on [nuclear](https://github.com/nukeop/nuclear), copyright nukeop and nuclear contributors, licensed AGPL-3.0-only. sonarium changes stay AGPL-3.0-only. the android app lives at [sonariumapp/sonarium](https://github.com/sonariumapp/sonarium).
