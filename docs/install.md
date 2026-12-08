# install

the desktop port is not released yet. there is no public download, no package
and no supported install path. the scripts below exist so the first release
can be installed without a manual download.

## linux

```sh
curl -fsSL https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.sh | sh
```

installs the AppImage to `~/.local/bin/sonarium`, verifies its `.sha256` when
the release has one, and writes a desktop entry and icon. while the release is
private or absent the script stops with a clear message.

environment:

- `SONARIUM_VERSION` pin a version, e.g. `1.2.0`
- `SONARIUM_INSTALL_DIR` install somewhere other than `~/.local/bin`
- `SONARIUM_NO_DESKTOP=1` skip the desktop entry and icon

## windows

```powershell
irm https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.ps1 | iex
```

downloads the NSIS or MSI installer, verifies its `.sha256` when present and
runs it silently. `SONARIUM_VERSION` pins a version.

## distro packages

appimage, flatpak, deb, rpm, nix, aur, void and gentoo are the targets. see
`docs/platform-support.md` and `packaging/` as they land. nothing there is
built or tested yet.

## uninstall

- linux: remove `~/.local/bin/sonarium`, `~/.local/share/applications/sonarium.desktop`
  and `~/.local/share/icons/hicolor/scalable/apps/sonarium.svg`
- windows: uninstall Sonarium from settings, apps
