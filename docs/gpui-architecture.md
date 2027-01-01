# gpui architecture and shared core

Sonarium's native desktop shell is `apps/sonarium-gpui` in the root Cargo
workspace. It is intentionally separate from `packages/player/src-tauri` so the
shared crates can be consumed by the Android app without pulling in Tauri or a
desktop GUI toolkit. `v1.0.0-beta.1` is the first public release of the native
GPUI shell.

## Workspace layout

| crate / app | role |
| --- | --- |
| `crates/sonarium-core` | Tauri-free platform core: SQLite history database and corruption quarantine, backups, HTTP/network validation and strict offline gate, adblock hosts, local stream server, Sonarium API client. |
| `crates/sonarium-themes` | Parses the existing v2 JSON theme files (`vars`/`dark` maps) into typed, resolved theme tokens (`oklch`, hex, 8-digit hex) shared by desktop and mobile. |
| `crates/sonarium-plugin-ui` | Declarative plugin UI schema (`section`, `row`, `text`, `status`, `input`, `button`, `list`, `divider`), validation limits, action events, and JSON schema export. No HTML/React/DOM. |
| `crates/sonarium-plugins` | Typed plugin manifests and permissions, native core plugins (Monochrome, YouTube, archive.org, e2e sync, Spotify public sync), and the QuickJS JSON-RPC 2.0 host for community plugins (`ui.render`, `ui.action`). |
| `apps/sonarium-gpui` | Native GPUI desktop shell that renders plugin `UiDocument`s with themes resolved from the shared theme crate. |

The legacy Tauri package is excluded from the workspace (`exclude =
["packages/player/src-tauri"]`); it keeps its own upstream build and is not the
shipping desktop shell. The native GPUI shell is what `packaging/` packages as
AppImage, tar.gz, deb, rpm, Flatpak and Arch/AUR.

## Plugin UI contract

Plugins return declarative JSON validated by `sonarium-plugin-ui`. The GPUI
shell renders those nodes natively with GPUI; Android renders the same schema
with native views. Actions carry the input values and are dispatched back to
the plugin host. Core plugins are native Rust modules in
`sonarium-plugins::native`; community plugins run headless in QuickJS and speak
JSON-RPC 2.0 with source/response size limits and manifest-declared
permissions.

## Theme contract

Theme files stay in the existing v2 JSON format (`sonarium-themes/v2/themes` and
`schema/v2/theme-file.schema.json`). `sonarium-themes` resolves either `light`
or `dark` mode into the same canonical token set for desktop and mobile, so both
ports read the same palette files without CSS/Tailwind forks.

## Security parity with mobile

The native desktop shell has been brought in line with the hardened mobile
modules: private-network/SSRF validation (`net.rs`), strict offline enforcement
incl. downloads/yt-dlp/album art/Jam settings protection, token-authenticated
local stream server (`stream_server.rs`), and adblock hosts. Mobile gained the
desktop SQLite corruption quarantine/recovery flow plus its Android-specific
`HistoryDb` locking, Media3/native plugin paths, and backup format. Desktop
features (local library, Jam views/UI and remote control, MPRIS, Discord Rich
Presence and MPD) live in the native GPUI shell.

## Building and testing

```sh
cargo test --workspace
cargo build --release --locked -p sonarium-gpui
```

On Linux, GPUI needs the X11/xkbcommon development libraries at link time
(`libxcb`, `libxkbcommon`, `libxkbcommon-x11`), plus `libasound2-dev` and
`libvulkan-dev`. If they are installed outside the default linker search path
(for example under Homebrew on an immutable distro), export `LIBRARY_PATH` to
that library directory before building or testing.

Linux packages are built with `./packaging/build-linux.sh` and
`./packaging/build-flatpak.sh`; the release workflow is
`.github/workflows/release-desktop.yml`.
