# windows

the windows port runs on the tauri 2 / webview2 stack. installers are built on
`windows-latest`; nothing below has been run on real windows hardware yet.

## supported versions

- windows 10 version 1809 (build 17763) or newer
- windows 11, any release

windows 10 releases before 1809, windows 8.1 and windows 7 are out of scope:
webview2 itself no longer supports them, so neither can the app. arm64 is not
shipped, see below.

## webview2

webview2 is the renderer and the ui engine; the app does not bundle one.
the evergreen runtime is required and is installed by the installer when it is
missing:

- `bundle.windows.webviewInstallMode` is `downloadBootstrapper` with
  `silent: true`
- the nsis and msi installers download microsoft's evergreen bootstrapper and
  run it without ui when no runtime is present
- the bootstrapper needs an internet connection during install; on an offline
  machine the install fails unless webview2 was preinstalled
- an already installed runtime at the same or newer version is left alone; the
  bootstrapper does not downgrade it
- runtime updates afterwards come from windows update / the evergreen runtime,
  not from sonarium

if offline installs ever become a requirement, switch the mode to
`embedBootstrapper` (installer grows ~1.8mb, still needs the network) or
`offlineInstaller` (installer grows ~127mb, no network).

## install

both installers are built from `tauri.conf.json`, no post-processing:

- nsis, `Sonarium-*-setup.exe`: `installMode: currentUser`. installs under
  `%LOCALAPPDATA%\Sonarium`, registers the uninstall entry under `HKCU`, and
  needs no elevation. this is the installer the in-app updater and
  `install.ps1` use.
- msi, `Sonarium-*.msi`: per-machine, installs under `%ProgramFiles%`,
  registers under `HKLM` and prompts for elevation. tauri's wix template is
  per-machine only; there is no per-user msi without a custom `.wxs`.

bundle targets are `all`, which resolves to msi plus nsis on windows; the
release workflows pass `--bundles nsis,msi` explicitly as well. see
`docs/install.md` for the install scripts and `docs/platform-support.md` for
the platform matrix.

the in-app updater (`self_update_windows`) only knows the nsis setup exe, so an
msi install updates into a per-user nsis install next to the per-machine one.
there is no msi update path yet.

## media controls and taskbar

- smtc (system media transport controls) via souvlaki's winrt backend, bound
  to the main window's hwnd
- windows 11: sonarium appears in the media flyout above quick settings
- windows 10: sonarium appears in the media controls above the volume osd
- hardware media keys and bluetooth/headset buttons go through smtc to the
  last active session
- surfaced: title, artist, album, duration, artwork, play, pause, stop,
  previous, next, seek, repeat, shuffle, volume
- artwork is passed as a uri; remote covers need network access and can fail
  or stay stale when a track has no cover
- no custom thumbnail toolbar (`ITaskbarList3`) is implemented, so there are
  no app-drawn buttons on the taskbar thumbnail; the flyout controls above are
  windows' own smtc ui
- no tray icon is implemented either

## audio output

playback happens in the webview, so windows sees chromium's wasapi shared-mode
renderer, not a native rust audio backend. there is no cpal/rodio/wasapi layer
in `src-tauri`.

- shared mode only: no exclusive-mode option, no sample-rate or buffer
  control, no output device picker
- the default output device is whatever windows has selected; switching
  devices mid-track is handled by the os
- `win_mixer.rs` only labels audio sessions: it walks the msedgewebview2.exe
  child processes to find our webview and sets the display name and icon on
  each render session, so the volume mixer shows "Sonarium" instead of "edge
  webview2". it does not touch volume or the audio stream itself
- the volume mixer label is per render device and is applied to existing and
  new sessions

## arm64

- no arm64 installer is built or published; only `x86_64-pc-windows-msvc` is
  in the release matrix
- windows on arm (snapdragon x, surface pro x, etc.) runs the x64 build under
  emulation; this is expected to work but is untested
- the rust and rust-adjacent code is arch-neutral on windows (`windows` crate
  win32 calls, smtc winrt, toolhelp), and `ytdlp_setup.rs` has an
  `aarch64-pc-windows-msvc` branch for `yt-dlp_win_arm64`, but that path has
  never been built
- a native arm64 build needs the arm64 webview2 runtime, an arm64 nsis target
  and either arm64 wix or an nsis-only release

## not hardware verified

everything in this file is a target, not a test report. in particular:

- clean windows 10 1809 and clean windows 11 installs, including the webview2
  bootstrapper actually running silently
- the msi elevation flow and the per-user nsis install side by side
- smtc metadata, artwork and seek from the flyout, media keys on real hardware
- the volume mixer label with multiple output devices, and after changing the
  default device
- audio output through wasapi shared mode, including device hot-swap
- windows on arm under emulation
- unsigned installer behaviour: smart screen and defender warnings are
  expected, there is no code signing certificate configured

the release workflows build on `windows-latest`, which only proves the code
compiles and bundles. ci does not build or test windows at all.
