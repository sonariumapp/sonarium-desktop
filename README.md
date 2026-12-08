# sonarium desktop

a desktop port of sonarium, a mobile and desktop first music player.
local files, downloads, playlists, lyrics, plugins.

built on the nuclear desktop codebase.

status: early. the upstream code is in this repo, but the sonarium port is not
finished, not packaged and not released. the android app is the current release.

install scripts exist for linux and windows, but they stop until a public
release exists. see `docs/install.md`.

## platforms

linux first, and not one distro. the target is the same app on Void, Gentoo,
NixOS, Debian, Ubuntu, Fedora, Arch, openSUSE and anything else that can run
WebKitGTK and GStreamer.

packaging targets:

- appimage, built against an old glibc baseline so it runs on current and older distros
- flatpak
- deb and rpm
- nix flake, with a package and a dev shell
- aur
- void xbps template
- gentoo ebuild
- source tarball

display and desktop:

- wayland native
- x11 native and xwayland
- no gnome or kde dependency; xdg desktop portals for file dialogs
- tray is optional and uses statusnotifier where the de or wm supports it
- mpris for media keys, playerctl and lock screen controls

audio:

- pipewire, pulseaudio and raw alsa through gstreamer
- gst-libav plus the good, bad and ugly plugin sets are runtime dependencies
- hardware decode is best effort and never required for playback

macos and windows come from the nuclear base and are not the current focus.

## build

needs node 24+, pnpm 12, rust, WebKitGTK 4.1, libappindicator3, librsvg and
gstreamer with its plugins.

```sh
corepack pnpm install
corepack pnpm tauri build
```

the desktop build is untested as a sonarium product. treat the upstream build
instructions as the source of truth until the port lands.

## attribution

sonarium desktop is based on [nuclear](https://github.com/nukeop/nuclear),
copyright nukeop and nuclear contributors, licensed AGPL-3.0-only. sonarium
changes stay AGPL-3.0-only.

the android app lives at [sonariumapp/sonarium](https://github.com/sonariumapp/sonarium).
