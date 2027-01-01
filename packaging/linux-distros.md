# gentoo, void, nix, OmniOS and OmniPM packaging

beta recipes for sonarium desktop `1.0.0-beta.1`, native GPUI binary
(`cargo build --release --locked -p sonarium-gpui` -> `target/release/sonarium`).
the binary links `alsa-lib`, `libxcb`, `libxkbcommon`, `libxkbcommon-x11` and
loads the wayland client and vulkan loader at runtime. there is no gtk,
webkit2gtk or gstreamer dependency.

## gentoo

- `gentoo/sonarium-desktop-1.0.0_beta.1.ebuild` builds from
  `sonarium-desktop-1.0.0-beta.1.tar.gz` with `cargo.eclass` (`CRATES` generated
  from root `Cargo.lock`, 867 crate entries).
- installs `/usr/bin/sonarium`, desktop entry, metainfo, LICENSE, and hicolor
  icons (scalable svg plus 32/64/128/256/512 png).
- the source tarball url matches `packaging/arch/PKGBUILD`. if the release only
  ships the GitHub tag archive, use
  `https://github.com/sonariumapp/sonarium-desktop/archive/refs/tags/v${MY_PV}.tar.gz
  -> ${P}.tar.gz` (same extract dir `sonarium-desktop-1.0.0-beta.1`).
- `MANIFEST` is not committed: crate hashes are in `Cargo.lock`, but the release
  source tarball does not exist yet and Gentoo manifests need BLAKE2B + SHA512
  for every distfile. after the release, in an overlay copy:

```sh
cd packaging/gentoo
# put the ebuild in e.g. app-misc/sonarium-desktop/, then:
ebuild sonarium-desktop-1.0.0_beta.1.ebuild manifest
pkgcheck scan --net app-misc/sonarium-desktop
```

local test:

```sh
sudo emerge --ask app-misc/sonarium-desktop
```

## void linux

`void/template` is an xbps-src template (`pkgver=1.0.0beta1`; the release tag is
kept in `_release=1.0.0-beta.1` for distfile names and `wrksrc`).

before building, replace `checksum=SOURCE_SHA256` with the sha256 of
`sonarium-desktop-1.0.0-beta.1.tar.gz`:

```sh
sha256sum sonarium-desktop-1.0.0-beta.1.tar.gz
cp packaging/void/template \
  void-packages/srcpkgs/sonarium-desktop/template
cd void-packages
./xbps-src pkg sonarium-desktop
xi sonarium-desktop
```

runtime deps: `alsa-lib`, `libxcb`, `libxkbcommon`, `libxkbcommon-x11`,
`wayland`, `vulkan-loader`. build deps: their `-devel` packages plus cargo,
pkg-config and clang.

## nix

`nix/package.nix` is a `rustPlatform.buildRustPackage` derivation using the root
`Cargo.lock`. it builds `sonarium-gpui`, installs `/bin/sonarium`, and on Linux
installs the desktop file, metainfo, LICENSE and hicolor icons. `flake.nix` now
exposes `packages.<system>.sonarium-desktop` and `packages.<system>.default` on
`x86_64-linux` and `aarch64-linux`; existing `devShells` and `formatter` are
unchanged. macOS is listed in `meta.platforms` and installs the binary only, but
is not built or verified by the project yet.

```sh
nix build .#sonarium-desktop
./result/bin/sonarium
nix run .#sonarium-desktop
```

or from another flake:

```nix
sonarium-desktop = pkgs.callPackage ./path/to/packaging/nix/package.nix { };
```

if a future `Cargo.lock` changes, Nix uses it directly; Gentoo's `CRATES` list
still needs regenerating from `Cargo.lock` and Void needs its checksum updated.

## omnios

[OmniOS](https://github.com/ArchMagikXIII/OmniOS) is an independent LFS-based
Linux distro (not illumos OmniOS). it uses
[OmniPM](https://github.com/ArchMagikXIII/OmniPM) (`omni`) and the `.omni`
package format: tar.zst with `.PKGINFO` (`pkgname=sonarium-desktop`,
`pkgver=1.0.0-beta.1`, `arch=x86_64`, deps), optional `.INSTALL` and payload
under `/`.

`omnios/sonarium-desktop.recipe` is the OmniOS recipe; copy it into OmniOS
`packages/recipes/`. it builds from the prebuilt release tarball, so no cargo
or rust is needed on OmniOS. runtime deps: `libxcb`, `libxkbcommon`,
`libxkbcommon-x11`, `alsa-lib`, `vulkan-icd-loader`, `wayland`, `mesa`,
`pipewire`, `wireplumber`. audio uses ALSA through PipeWire (`pipewire` provides
the server/ALSA plugin and `pw-dump`, `wireplumber` the session manager).

build a `.omni` locally from the release binary:

```sh
./packaging/build-omnios.sh
sudo omni install ./dist/sonarium-desktop-1.0.0-beta.1.omni
```

see `omnios/README.md` for recipe notes.

## omnipm

`build-omnipm.sh` builds OmniPM's Omni-native format (`.omni.tar.zst` with
`.omni-meta.json`):

```sh
./packaging/build-omnipm.sh
```

output: `dist/sonarium-desktop-1.0.0-beta.1-x86_64.omni.tar.zst`. see
`omnipm/README.md` for exactly supported install usage.

the OmniOS and OmniPM packages are built and validated against the format
locally; they were not run on OmniOS hardware here.

## remaining release steps

1. confirm the release workflow uploads `sonarium-desktop-1.0.0-beta.1.tar.gz`
   (same expectation as Arch, Gentoo and OmniOS; otherwise switch all source
   recipes to the GitHub tag archive).
2. fill the tarball sha256 in `packaging/void/template` (replacing
   `SOURCE_SHA256`), and generate the Gentoo `Manifest`.
3. run `xbps-src pkg`, `ebuild ... manifest` / `pkgcheck`, and `nix build` on a
   machine with the matching tooling; none were run here.
4. build and test the `.omni` and `.omni.tar.zst` packages on OmniOS/OmniPM;
   the builders were only checked against the package format locally.
