# OmniOS packaging

OmniOS (https://github.com/ArchMagikXIII/OmniOS) uses OmniPM (`omni`) and its
`.omni` package format: a tar.zst archive with `.PKGINFO`, an optional
`.INSTALL` scriptlet, and payload paths relative to `/`.

the recipe repacks the prebuilt Linux x86_64 release tarball
(`Sonarium-1.0.0-beta.1-linux-x86_64.tar.gz` from the GitHub release) and
strips the staged binary. no cargo or rust toolchain is needed on OmniOS, and
installing the `.omni` is a single zstd archive extraction with no source build
or cross-distro package conversion.

## install the release package

```sh
sudo omni install ./sonarium-desktop-1.0.0-beta.1.omni
```

or build the `.omni` from this repo with a local release binary:

```sh
cargo build --release -p sonarium-gpui
packaging/build-omnios.sh
# -> dist/sonarium-desktop-1.0.0-beta.1.omni
```

the builder requires `zstd` and only supports `ARCH=x86_64`.

## build inside the OmniOS tree

copy `sonarium-desktop.recipe` into an OmniOS checkout and build it there:

```sh
cp packaging/omnios/sonarium-desktop.recipe \
  /path/to/OmniOS/packages/recipes/sonarium-desktop.recipe
cd /path/to/OmniOS
./packages/build-packages.sh sonarium-desktop
# -> work/repo/sonarium-desktop-1.0.0-beta.1.omni
```

the recipe installs `/usr/bin/sonarium`, the desktop entry
(`/usr/share/applications/com.sonarium.desktop.desktop`), metainfo
(`/usr/share/metainfo/com.sonarium.desktop.metainfo.xml`), `LICENSE` under
`/usr/share/licenses/sonarium/`, and the 512x512 hicolor icon. the standalone
builder also ships the scalable svg and 32/64/128/256 png icons from
`flatpak/icons/`. `post_install`/`post_upgrade` refresh the desktop database
and icon cache when those tools are present.

## compatibility

the release asset is built locally on x86_64 Linux with glibc 2.44, which
matches OmniOS's glibc 2.44 (`lfs/versions.env` `GLIBC_VER=2.44`). it has not
been run on OmniOS hardware yet.

## dependencies

runtime `.PKGINFO` depends: `libxcb`, `libxkbcommon`, `libxkbcommon-x11`,
`alsa-lib`, `vulkan-icd-loader`, `wayland`, `mesa`, `pipewire`, `wireplumber`.
all are recipe names in the OmniOS `packages/recipes/` tree. audio output goes
through ALSA to PipeWire (`pipewire` provides the server, ALSA plugin and
`pw-dump`; `wireplumber` is the session manager). `post_install`/`post_upgrade`
also create the ALSA→PipeWire compatibility symlinks when missing
(`/usr/lib/alsa-lib -> ../lib64/alsa-lib`,
`/etc/alsa/conf.d/{50-pipewire.conf,99-pipewire-default.conf}` →
`/usr/share/alsa/alsa.conf.d/`), so Sonarium follows PipeWire's default sink
instead of falling back to the first raw HDMI device on OmniOS installs whose
pipewire package predates commit `193a89e`. the optional pinned output device
(`audio-device.txt` / `SONARIUM_AUDIO_DEVICE`) resolves PipeWire sinks via
`pw-dump`, or ALSA device names directly.

## bumping the version

for a new release, update the recipe:

- `PKGVER` to the release version (e.g. `1.0.0-beta.2`)
- `SOURCE_URL` and `SOURCE_FILE` follow `$PKGVER` automatically; adjust the
  asset naming only if the release tarball name changes
- `SHA256` to `sha256sum Sonarium-<ver>-linux-x86_64.tar.gz`

the builder reads the version from `apps/sonarium-gpui/Cargo.toml` unless one
is passed as the first argument.
