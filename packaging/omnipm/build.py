#!/usr/bin/env python3
import argparse
import hashlib
import io
import json
import os
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

FORMAT_NAME = "omni-package"
FORMAT_VERSION = 1
META_FILENAME = ".omni-meta.json"
NAME = "sonarium-desktop"
DEPS = [
    "libxcb",
    "libxkbcommon",
    "libxkbcommon-x11",
    "alsa-lib",
    "vulkan-icd-loader",
    "wayland",
    "mesa",
    "pipewire",
    "wireplumber",
]
POST_INSTALL = """\
if [ -d /usr/lib64/alsa-lib ] && [ ! -e /usr/lib/alsa-lib ] && [ ! -L /usr/lib/alsa-lib ]; then
  mkdir -p /usr/lib
  ln -sfn ../lib64/alsa-lib /usr/lib/alsa-lib
fi
if [ -d /usr/share/alsa/alsa.conf.d ]; then
  mkdir -p /etc/alsa/conf.d
  for conf in 50-pipewire.conf 99-pipewire-default.conf; do
    if [ -e "/usr/share/alsa/alsa.conf.d/$conf" ] && [ ! -e "/etc/alsa/conf.d/$conf" ] && [ ! -L "/etc/alsa/conf.d/$conf" ]; then
      ln -sfn "/usr/share/alsa/alsa.conf.d/$conf" "/etc/alsa/conf.d/$conf"
    fi
  done
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
fi
"""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def install_file(src: Path, dst: Path, mode: int) -> None:
    if not src.is_file():
        raise SystemExit(f"missing file: {src}")
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    os.chmod(dst, mode)


def validate(value: str, label: str) -> None:
    if not value:
        raise SystemExit(f"Omni package {label} is empty")
    if any(ord(c) < 32 or ord(c) == 127 or c.isspace() or c in "/\\" for c in value):
        raise SystemExit(f"invalid Omni package {label}: {value!r}")
    if ".." in value:
        raise SystemExit(f"invalid Omni package {label}: {value!r}")


def stage_payload(repo_root: Path, stage: Path, binary: Path) -> None:
    install_file(binary, stage / "usr/bin/sonarium", 0o755)
    strip = shutil.which("strip")
    if strip:
        subprocess.run(
            [strip, "--strip-unneeded", str(stage / "usr/bin/sonarium")],
            capture_output=True,
            check=False,
        )
    install_file(
        repo_root / "packaging/com.sonarium.desktop.desktop",
        stage / "usr/share/applications/com.sonarium.desktop.desktop",
        0o644,
    )
    install_file(
        repo_root / "packaging/com.sonarium.desktop.metainfo.xml",
        stage / "usr/share/metainfo/com.sonarium.desktop.metainfo.xml",
        0o644,
    )
    install_file(
        repo_root / "LICENSE",
        stage / "usr/share/licenses/sonarium/LICENSE",
        0o644,
    )
    for size in (32, 64, 128, 256, 512):
        install_file(
            repo_root / f"flatpak/icons/{size}x{size}.png",
            stage / f"usr/share/icons/hicolor/{size}x{size}/apps/com.sonarium.desktop.png",
            0o644,
        )
    install_file(
        repo_root / "flatpak/icons/com.sonarium.desktop.svg",
        stage / "usr/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg",
        0o644,
    )
    for cur, dirs, _names in os.walk(stage):
        for name in dirs:
            os.chmod(os.path.join(cur, name), 0o755)


def collect_files(stage: Path) -> list:
    entries = []
    for cur, dirs, names in os.walk(stage):
        dirs.sort()
        names.sort()
        for name in dirs:
            full = Path(cur) / name
            rel = full.relative_to(stage).as_posix()
            st = os.lstat(full)
            entry = {"path": "/" + rel, "mode": stat.S_IMODE(st.st_mode) & 0o777}
            if stat.S_ISLNK(st.st_mode):
                entry["type"] = "symlink"
                entry["link_target"] = os.readlink(full)
            else:
                entry["type"] = "directory"
            entries.append(entry)
        for name in names:
            full = Path(cur) / name
            rel = full.relative_to(stage).as_posix()
            st = os.lstat(full)
            entry = {"path": "/" + rel, "mode": stat.S_IMODE(st.st_mode) & 0o777}
            if stat.S_ISLNK(st.st_mode):
                entry["type"] = "symlink"
                entry["link_target"] = os.readlink(full)
            elif stat.S_ISREG(st.st_mode):
                entry["type"] = "file"
                entry["size"] = int(st.st_size)
                entry["sha256"] = sha256_file(full)
            else:
                raise SystemExit(f"unsupported payload file type: {rel!r}")
            entries.append(entry)
    entries.sort(key=lambda e: str(e["path"]))
    return entries


def write_tar(tar_path: Path, stage: Path, meta_bytes: bytes, entries: list) -> None:
    with tarfile.open(tar_path, "w", format=tarfile.PAX_FORMAT) as tar:
        for entry in entries:
            rel = entry["path"].lstrip("/")
            info = tarfile.TarInfo(rel)
            info.mode = entry["mode"]
            info.uid = 0
            info.gid = 0
            info.uname = ""
            info.gname = ""
            info.mtime = 0
            if entry["type"] == "directory":
                info.type = tarfile.DIRTYPE
                info.size = 0
                tar.addfile(info)
            elif entry["type"] == "symlink":
                info.type = tarfile.SYMTYPE
                info.linkname = entry["link_target"]
                info.size = 0
                tar.addfile(info)
            else:
                info.type = tarfile.REGTYPE
                info.size = entry["size"]
                with (stage / rel).open("rb") as fh:
                    tar.addfile(info, fh)
        info = tarfile.TarInfo(META_FILENAME)
        info.mode = 0o644
        info.uid = 0
        info.gid = 0
        info.uname = ""
        info.gname = ""
        info.mtime = 0
        info.size = len(meta_bytes)
        tar.addfile(info, io.BytesIO(meta_bytes))


def compress_zstd(tar_path: Path, out_path: Path) -> None:
    zstd = shutil.which("zstd")
    if zstd:
        p = subprocess.run(
            [zstd, "-q", "-f", "-T1", "-o", str(out_path), str(tar_path)],
            capture_output=True,
            text=True,
        )
        if p.returncode != 0:
            raise SystemExit(f"zstd failed: {(p.stderr or '').strip()}")
        return
    try:
        from compression import zstd as pyzstd
    except ImportError:
        raise SystemExit("zstd is required to pack .omni.tar.zst archives")
    with tar_path.open("rb") as src, pyzstd.open(out_path, "wb") as dst:
        shutil.copyfileobj(src, dst)


def main() -> int:
    parser = argparse.ArgumentParser(description="Build an OmniPM-native package")
    parser.add_argument("--repo-root", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--arch", required=True)
    parser.add_argument("--bin", required=True)
    parser.add_argument("--dist", required=True)
    args = parser.parse_args()

    repo_root = Path(args.repo_root)
    binary = Path(args.bin)
    dist = Path(args.dist)
    version = args.version.strip()
    arch = args.arch.strip()
    validate(version, "version")
    validate(arch, "architecture")
    if not NAME or not NAME[0].isalnum():
        raise SystemExit(f"invalid Omni package name: {NAME!r}")
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SystemExit(
            f"Release binary not found at {binary} — run: cargo build --release -p sonarium-gpui"
        )

    dist.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="omnipm-build-") as work:
        stage = Path(work) / "stage"
        stage.mkdir()
        stage_payload(repo_root, stage, binary)
        entries = collect_files(stage)
        release_url = (
            "https://github.com/sonariumapp/sonarium-desktop/releases/download/"
            f"v{version}/Sonarium-{version}-linux-{arch}.tar.gz"
        )
        meta = {
            "format": FORMAT_NAME,
            "format_version": FORMAT_VERSION,
            "name": NAME,
            "version": version,
            "arch": arch,
            "deps": list(DEPS),
            "provides": [],
            "conflicts": [],
            "scriptlets": {
                "post_install": POST_INSTALL,
                "post_upgrade": POST_INSTALL,
            },
            "source": {
                "kind": "release",
                "source": release_url,
                "url": "https://github.com/sonariumapp/sonarium-desktop",
                "artifact": Path(release_url).name,
                "binary": "target/release/sonarium",
            },
            "files": entries,
        }
        meta_bytes = json.dumps(meta, indent=2, ensure_ascii=False).encode("utf-8")
        tar_path = Path(work) / "package.tar"
        write_tar(tar_path, stage, meta_bytes, entries)

        safe_ver = version.replace("/", "_").replace(":", "_")
        safe_arch = arch.replace("/", "_")
        out = dist / f"{NAME}-{safe_ver}-{safe_arch}.omni.tar.zst"
        fd, tmp_name = tempfile.mkstemp(prefix=out.name + ".", suffix=".tmp", dir=dist)
        os.close(fd)
        tmp = Path(tmp_name)
        try:
            compress_zstd(tar_path, tmp)
            os.chmod(tmp, 0o644)
            os.replace(tmp, out)
        except BaseException:
            try:
                tmp.unlink()
            except OSError:
                pass
            raise
    print(f"Built {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
