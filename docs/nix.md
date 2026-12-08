# nix

the desktop repo ships a flake for development and a `shell.nix` wrapper for
classic `nix-shell`.

```sh
nix develop
# or
nix-shell
```

the shell has node 24, pnpm, rust, pkg-config and the Linux desktop libraries:
WebKitGTK 4.1, GTK3, libayatana-appindicator, librsvg, libsoup 3, GStreamer
with the good/bad/ugly/libav plugins, ALSA and SQLite.

```sh
corepack pnpm install
corepack pnpm tauri dev
```

## packaging

there is no `packages.default` yet. a full Tauri package needs the pnpm
dependency hash and a desktop bundle step; add it once the app has a stable
desktop build. the dev shell is the supported path today.

## notes

- Wayland and X11 both work through the system WebKitGTK/GTK stack.
- NVIDIA users may need `WEBKIT_DISABLE_DMABUF_RENDERER=1` if WebKit crashes on
  startup; this is a WebKitGTK issue, not a Sonarium setting.
- the flake targets `x86_64-linux` and `aarch64-linux`.
