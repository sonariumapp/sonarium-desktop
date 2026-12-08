# platform support

the desktop port targets linux first, then windows. macos comes from the
nuclear base and is not a focus.

## linux

- wayland native, x11 native and xwayland
- no gnome or kde dependency; xdg desktop portals for file dialogs
- mpris for media keys and playerctl
- tray is optional and uses statusnotifier where the desktop supports it
- pipewire, pulseaudio and raw alsa through gstreamer
- gst-libav plus the good, bad and ugly plugin sets are runtime dependencies

packaging targets: appimage, flatpak, deb, rpm, nix, aur, void and gentoo.

## windows

- webview2 runtime required
- msi/nsis installers, per-user install
- smtc media controls, taskbar thumbar and tray
- wasapi output through the system audio stack

## macos

- inherited from nuclear; not built or tested by the sonarium project yet

nothing here is hardware-verified. treat it as the target, not a claim.
