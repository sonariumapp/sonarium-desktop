# install

sonarium desktop v1.0.0-beta.1 is the first public beta; there is no stable
release yet. Linux packages: AppImage, tar.gz, .deb, .rpm, Flatpak,
Arch/AUR PKGBUILDs (including [VAUR](https://github.com/bflycomputer/vaur))
and OmniOS `.omni` (OmniPM).
snap packages are not supported; if you are migrating off snap, see
[unsnap](https://github.com/popey/unsnap) and its active forks
([ptrlow1/unsnap](https://github.com/ptrlow1/unsnap),
[robje/unsnap](https://github.com/robje/unsnap)) for the current snap to
Flatpak app list.

the release notes are in [docs/releases/1.0.0-beta.1.md](releases/1.0.0-beta.1.md).

## linux

```sh
curl -fsSL https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.sh | sh
```

installs the AppImage to `~/.local/bin/sonarium`, verifies it against
`SHA256SUMS.txt` (or a per-file `.sha256`) when present, and writes a
`com.sonarium.desktop.desktop` entry and `com.sonarium.desktop` icon. for the
beta, pin the version: `SONARIUM_VERSION=1.0.0-beta.1`. without a pin the
script uses the latest release, falling back to the newest release entry when
no stable release exists.

environment:

- `SONARIUM_VERSION` pin a version, e.g. `1.2.0` or `1.0.0-beta.1`
- `SONARIUM_INSTALL_DIR` install somewhere other than `~/.local/bin`
- `SONARIUM_NO_DESKTOP=1` skip the desktop entry and icon

## windows

```powershell
irm https://raw.githubusercontent.com/sonariumapp/sonarium-desktop/main/install.ps1 | iex
```

downloads the NSIS or MSI installer, verifies its `.sha256` when present and
runs it silently. `SONARIUM_VERSION` pins a version.

## distro packages

appimage, tar.gz, flatpak, deb, rpm, Arch/AUR and OmniOS `.omni` (OmniPM)
packages are supported for the 1.0.0-beta.1 release. see
`docs/platform-support.md`, `packaging/` and `aur/`. snap is not supported.

### flatpak

build a bundle locally with `./packaging/build-flatpak.sh`, or install from
Flathub once the `com.sonarium.desktop` manifest update is merged:

```sh
flatpak install flathub com.sonarium.desktop
```

### arch linux (aur / vaur)

the AUR recipes live in `aur/` (`sonarium-desktop-bin` and
`sonarium-desktop`). if the AUR is unreachable, [VAUR](https://github.com/bflycomputer/vaur)
is a drop-in verified AUR replacement:

```sh
yay --aururl https://vaur.butterfly.so --aurrpcurl https://vaur.butterfly.so/rpc --save
yay -Scc --aur
```

for paru, set `AurUrl = https://vaur.butterfly.so` under `[options]` in
`/etc/paru.conf` (or `~/.config/paru/paru.conf`) and clear the cache with
`paru -Sccd --aur`.

### omnios / omnipm

[OmniOS](https://github.com/ArchMagikXIII/OmniOS) is an independent LFS-based
Linux distro using [OmniPM](https://github.com/ArchMagikXIII/OmniPM) (`omni`)
and `.omni` packages (tar.zst with `.PKGINFO`, optional `.INSTALL` and payload
under `/`). the recipe is `packaging/omnios/sonarium-desktop.recipe`; copy it
into OmniOS `packages/recipes/`. it builds from the prebuilt release tarball
and does not need cargo or rust on OmniOS.

the beta release carries `sonarium-desktop-1.0.0-beta.1.omni` as a prebuilt,
stripped asset, so OmniOS does not need to build Rust, convert cargo from
another distro, or compile from source. install it with `omni`:

```sh
sudo omni install ./sonarium-desktop-1.0.0-beta.1.omni
```

build the same `.omni` locally with `./packaging/build-omnios.sh`
(`dist/sonarium-desktop-1.0.0-beta.1.omni`).

runtime deps: `libxcb`, `libxkbcommon`, `libxkbcommon-x11`, `alsa-lib`,
`vulkan-icd-loader`, `wayland`, `mesa`, `pipewire`, `wireplumber`. audio uses
ALSA through PipeWire; the package pulls `pipewire` and `wireplumber` for the
server/session manager and `pw-dump` device lookup. its install/upgrade
scriptlets also add the ALSA→PipeWire symlinks if the host's pipewire package
predates OmniOS commit `193a89e`, so output follows PipeWire's default sink
instead of the first raw HDMI device.

OmniPM's own native format (`.omni.tar.zst` with `.omni-meta.json`) is built by
`./packaging/build-omnipm.sh` (`dist/sonarium-desktop-1.0.0-beta.1-x86_64.omni.tar.zst`);
see `packaging/omnipm/README.md` for supported install usage.

these packages are built and checked against the format locally, not run on
OmniOS hardware here.

## uninstall

- linux: remove `~/.local/bin/sonarium`, `~/.local/share/applications/com.sonarium.desktop.desktop`
  and `~/.local/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg`
- windows: uninstall Sonarium from settings, apps
