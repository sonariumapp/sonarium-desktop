# arch / aur

two arch recipes for sonarium desktop v1.0.0-beta.1:

- `sonarium-desktop` builds the native GPUI binary from the
  `sonarium-desktop-1.0.0-beta.1.tar.gz` source tarball
- `sonarium-desktop-bin` installs the prebuilt
  `Sonarium-1.0.0-beta.1-linux-x86_64.tar.gz` portable tarball (binary,
  desktop entry, metainfo, license and 512px icon)

both target `x86_64`, install `/usr/bin/sonarium`, and pin their downloads
with sha256. the `SOURCE_SHA256` and `BIN_SHA256` values in this repo are
placeholders until the release tarballs are built; replace them with the real
sha256 before publishing (never `SKIP`).

## install

from the aur once published:

```
yay -S sonarium-desktop-bin
yay -S sonarium-desktop
```

or with paru:

```
paru -S sonarium-desktop-bin
paru -S sonarium-desktop
```

### via vaur

[vaur](https://github.com/bflycomputer/vaur) is a verified subset of the aur.
it enforces reproducible `.SRCINFO` metadata and pinned downloads, and mirrors
recipes from upstream aur history; push the package to the aur first, vaur
picks it up from there (new packages cannot be submitted to vaur directly).

point yay at vaur and clear its aur cache:

```
yay --aururl https://vaur.butterfly.so --aurrpcurl https://vaur.butterfly.so/rpc --save
yay -Scc --aur
yay -S sonarium-desktop-bin
```

for paru, set `AurUrl = https://vaur.butterfly.so` under `[options]` in
`paru.conf` (use `/etc/paru.conf` or `~/.config/paru/paru.conf`), then:

```
paru -Sccd --aur
paru -S sonarium-desktop-bin
```

both recipes are vaur-compliant: `.SRCINFO` is byte-for-byte reproducible with
`makepkg --printsrcinfo`, and every remote source has a pinned sha256. vaur is
only allowed to regenerate `.SRCINFO`; keep the pkgbuilds standard arch format
so the published recipe matches the aur one.

## updating

bin package (downloads the release tarball, computes `BIN_SHA256`, renders
`sonarium-desktop-bin/PKGBUILD.template`, generates `.SRCINFO` and pushes to
the aur repo):

```
./aur/update-aur.sh --version 1.0.0-beta.1 --pkgrel 1 --dry-run
./aur/update-aur.sh --version 1.0.0-beta.1 --pkgrel 1
```

source package (and the local `sonarium-desktop-bin/PKGBUILD`,
`aur/PKGBUILD` copies):

```
sha256sum sonarium-desktop-1.0.0-beta.1.tar.gz
sha256sum Sonarium-1.0.0-beta.1-linux-x86_64.tar.gz
```

put the source hash into `SOURCE_SHA256` in `sonarium-desktop/PKGBUILD`,
`.SRCINFO` and `packaging/arch/PKGBUILD`, and the bin hash into `BIN_SHA256`
in `sonarium-desktop-bin/PKGBUILD`, `aur/PKGBUILD` and their `.SRCINFO` files.
then regenerate the metadata:

```
(cd aur/sonarium-desktop && makepkg --printsrcinfo > .SRCINFO)
(cd aur/sonarium-desktop-bin && makepkg --printsrcinfo > .SRCINFO)
(cd aur && makepkg --printsrcinfo > .SRCINFO)
```

verify before publishing:

```
(cd aur/sonarium-desktop && makepkg --printsrcinfo | diff -u .SRCINFO -)
(cd aur/sonarium-desktop-bin && makepkg --printsrcinfo | diff -u .SRCINFO -)
(cd aur && makepkg --printsrcinfo | diff -u .SRCINFO -)
bash -n aur/update-aur.sh
bash -n aur/sonarium-desktop/PKGBUILD
bash -n aur/sonarium-desktop-bin/PKGBUILD
bash -n packaging/arch/PKGBUILD
```
