# platform support

the desktop port targets linux first, then windows. macos comes from the
nuclear base and is not a focus.

## linux

- wayland native is preferred, xwayland/x11 is the automatic fallback when a
  wayland session is not available
- `SONARIUM_FORCE_X11=1` forces x11 when a compositor misbehaves
- no gnome or kde dependency; xdg desktop portals for file dialogs
- mpris for media keys and playerctl
- a tray is a target, not implemented yet
- pulseaudio through gstreamer; pipewire through its pulse server. raw alsa and a device picker are not implemented yet
- gst-libav plus the good, bad and ugly plugin sets are runtime dependencies

built today: appimage, deb and rpm. flatpak, snap and aur manifests are in the tree but not hardware-verified. nix, void and gentoo are targets.

## windows

- windows 10 1809+ and windows 11; webview2 runtime required (silent evergreen bootstrapper)
- msi and nsis (.exe) installers; nsis is per-user
- smtc media controls, taskbar thumbar and tray
- wasapi output through the system audio stack

## macos

- inherited from nuclear; not built or tested by the sonarium project yet

nothing here is hardware-verified. treat it as the target, not a claim.
