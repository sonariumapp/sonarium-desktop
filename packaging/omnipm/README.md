# OmniPM packaging

OmniPM (https://github.com/ArchMagikXIII/OmniPM) has two package formats:

- OmniOS `.omni` (tar.zst with `.PKGINFO`, optional `.INSTALL` and payload under
  `/`). this is the native format used by OmniOS and is installed with
  `sudo omni install ./sonarium-desktop-1.0.0-beta.1.omni`. build it with
  `packaging/build-omnios.sh`; see `packaging/omnios/README.md`. OmniOS users
  should use this package.
- OmniPM-native `.omni.tar.zst` with `.omni-meta.json` at the archive root
  (format `omni-package`, format_version 1). this is the format produced by
  `omni convert ... --target omni` and consumed by `omni.native` and the
  Omni-native installed database (`/var/lib/omnipkg/installed-db.json` for
  root `/`, `~/.local/share/omnipkg/installed-db.json` for other roots).

`build-omnipm.sh` builds the OmniPM-native package from the release binary.

## build

```sh
cargo build --release -p sonarium-gpui
./packaging/build-omnipm.sh
# -> dist/sonarium-desktop-1.0.0-beta.1-x86_64.omni.tar.zst
```

interface matches `packaging/build-linux.sh`:

- first argument: version (default from `apps/sonarium-gpui/Cargo.toml`)
- `SONARIUM_BIN`: binary path (default `target/release/sonarium`)
- `SONARIUM_DIST_DIR`: output directory (default `dist`)
- `ARCH`: `x86_64` (default), `amd64` -> `x86_64`, `aarch64`/`arm64` ->
  `aarch64`; any other value fails

packaging needs `python3` (stdlib only) and `zstd` (the helper also falls back
to Python's `compression.zstd` when the CLI is absent). `bsdtar` is not needed
to build, but OmniPM's reader/installer requires `bsdtar` on the machine that
reads or installs the package.

## package contents

payload paths are relative to `/` in the tar archive and leading `/` in the
metadata file list:

- `/usr/bin/sonarium` (0755)
- `/usr/share/applications/com.sonarium.desktop.desktop` (0644)
- `/usr/share/metainfo/com.sonarium.desktop.metainfo.xml` (0644)
- `/usr/share/licenses/sonarium/LICENSE` (0644)
- `/usr/share/icons/hicolor/{32x32,64x64,128x128,256x256,512x512}/apps/com.sonarium.desktop.png`
  and `/usr/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg` (0644)

`.omni-meta.json` records `name=sonarium-desktop`, version, arch, sorted
directory/file entries with modes (0755 dirs/binary, 0644 files, no setuid),
sizes and SHA256 for files, `post_install`/`post_upgrade` scriptlet bodies
(guarded `update-desktop-database` and `gtk-update-icon-cache`, run by OmniPM
only on real `/` installs), and `source` provenance pointing at the GitHub
release artifact. `provides` and `conflicts` are empty.

deps use the same runtime library names as the other Linux packages:
`libxcb`, `libxkbcommon`, `libxkbcommon-x11`, `alsa-lib`, `vulkan-icd-loader`,
`wayland`, `mesa`, `pipewire`, `wireplumber`. audio uses ALSA through PipeWire
(`pipewire` provides the server/ALSA plugin and `pw-dump`, `wireplumber` the
session manager). `post_install`/`post_upgrade` also create the OmniOS
ALSA→PipeWire compatibility symlinks when missing
(`/usr/lib/alsa-lib -> ../lib64/alsa-lib`,
`/etc/alsa/conf.d/{50-pipewire.conf,99-pipewire-default.conf}`) so audio
follows PipeWire's default sink on installs whose pipewire package predates
OmniOS commit `193a89e`. OmniPM checks these against installed Omni
packages, the host package manager's names and `base-provides.json`; on hosts
with different package names, seed base provides (`omni base-provides --db
<path>`) or pass `force=True` to the native API.

## install

OmniPM's CLI has no direct command to install a local `.omni.tar.zst` file.
`omni convert file.omni.tar.zst --target omni` only reports that it is already
an Omni package and exits without installing, and `omni install
./file.omni.tar.zst` does not recognize the Omni-native file suffix. Do not
use the OmniOS `.omni` command on this package; on OmniOS use the `.omni` built
by `packaging/build-omnios.sh` instead.

install the Omni-native package through OmniPM's Python API:

```sh
# install into / (trusted input; runs post_install as root, needs sudo)
sudo env PYTHONPATH=/path/to/OmniPM python3 - <<'PY'
from omni.native import install_omni_package
files = install_omni_package(
    "dist/sonarium-desktop-1.0.0-beta.1-x86_64.omni.tar.zst",
    root="/",
    execute_scriptlets=True,
)
print(f"installed {len(files)} paths")
PY
```

pass `force=True` when dependencies are intentionally unsatisfied, or install
into a staging root with `root="/some/root"` and `db="/some/db.json"`. once
installed, `omni remove sonarium-desktop` removes it from the native database
(use `omni.native.remove_omni_package` with the same `root`/`db` for other
roots). Omni-native packages are trusted input; the payload hashes only prove
the archive matches its own metadata.

## validation

built and checked locally against OmniPM (`read_omni_package`,
`install_omni_package`, `remove_omni_package` in temp roots); scriptlets were
not run during validation and the package has not been run on OmniOS hardware.
