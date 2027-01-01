# platform support

the desktop port targets linux first, then windows. macos comes from the
core and is not a focus.

## linux

- wayland native is preferred, xwayland/x11 is the automatic fallback when a
  wayland session is not available
- `SONARIUM_FORCE_X11=1` forces x11 when a compositor misbehaves
- no gnome or kde dependency; xdg desktop portals for file dialogs
- mpris for media keys and playerctl
- a tray is a target, not implemented yet
- native audio through ALSA/PipeWire (rodio); an optional preferred output device can be pinned via `audio-device.txt` or `SONARIUM_AUDIO_DEVICE`
- no gstreamer, webkit2gtk or gtk runtime dependency for the native GPUI shell

packages for 1.0.0-beta.1: AppImage, tar.gz, .deb, .rpm, Flatpak, Arch/AUR PKGBUILDs (including VAUR (https://github.com/bflycomputer/vaur)) and OmniOS `.omni` (OmniPM). `packaging/` builds them, including `packaging/omnios/` (recipe) and `packaging/build-omnios.sh` / `packaging/build-omnipm.sh`; `.github/workflows/release-desktop.yml` is the native release workflow.

snap is not supported. snap confinement and the snap store create packaging and runtime friction for a native Wayland/X11 player; use `unsnap` (https://github.com/popey/unsnap) or an active fork with the updated snap-to-flatpak list (https://github.com/ptrlow1/unsnap, https://github.com/robje/unsnap) to migrate to Flatpak. nix, void and gentoo recipes are included; OmniOS/OmniPM packages are built and validated against the package format locally, not run on OmniOS hardware here.

## windows

- native GPUI shell builds for windows 10 and 11; not hardware-verified yet
- msi and nsis (.exe) installers are the target; not packaged for 1.0.0-beta.1
- smtc media controls, taskbar thumbar and tray are targets
- wasapi output through the system audio stack

## macos

- native GPUI shell builds; not built or tested by the sonarium project yet

nothing here is hardware-verified. treat it as the target, not a claim.
