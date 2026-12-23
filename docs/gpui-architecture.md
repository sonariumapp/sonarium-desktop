# gpui architecture and shared core

Sonarium's native desktop shell lives in the root Cargo workspace on the `gpui`
branch. It is intentionally separate from `packages/player/src-tauri` so the
shared crates can be consumed by the Android app without pulling in Tauri or a
desktop GUI toolkit.

## Workspace layout

| crate / app | role |
| --- | --- |
| `crates/sonarium-core` | Tauri-free platform core: SQLite history database and corruption quarantine, backups, HTTP/network validation and strict offline gate, adblock hosts, local stream server, Sonarium API client. |
| `crates/sonarium-themes` | Parses the existing v2 JSON theme files (`vars`/`dark` maps) into typed, resolved theme tokens (`oklch`, hex, 8-digit hex) shared by desktop and mobile. |
| `crates/sonarium-plugin-ui` | Declarative plugin UI schema (`section`, `row`, `text`, `status`, `input`, `button`, `list`, `divider`), validation limits, action events, and JSON schema export. No HTML/React/DOM. |
| `crates/sonarium-plugins` | Typed plugin manifests and permissions, native core plugins (Monochrome, YouTube, archive.org, e2e sync, Spotify public sync), and the QuickJS JSON-RPC 2.0 host for community plugins (`ui.render`, `ui.action`). |
| `apps/sonarium-gpui` | Native GPUI desktop shell that renders plugin `UiDocument`s with themes resolved from the shared theme crate. |

The existing Tauri package is excluded from the workspace (`exclude =
["packages/player/src-tauri"]`); it keeps its own build and remains the current
shipping desktop shell while the GPUI shell grows.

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

The Tauri desktop shell has been brought in line with the hardened mobile
modules: private-network/SSRF validation (`net.rs`), strict offline enforcement
incl. downloads/yt-dlp/album art/Jam settings protection (`offline.rs`,
`commands.rs`, `ytdlp*.rs`, `http_api`), token-authenticated local stream server
(`stream_server.rs`, with desktop karaoke route preserved and frontend auth
wiring), and adblock hosts. Mobile gained the desktop SQLite corruption
quarantine/recovery flow (`db.rs`, `history/mod.rs`, `history_take_recovery_notice`
plus the frontend toast) and keeps its Android-specific `HistoryDb` locking,
Media3/native plugin paths, and backup format. Desktop-only features
(local library, MCP, Jam views/UI, self-update, tray/windows) remain in the
desktop shell.

## Building and testing

```sh
cargo test --workspace
cargo check -p sonarium-gpui
```

On Linux, GPUI needs the X11/xkbcommon development libraries at link time
(`libxcb`, `libxkbcommon`, `libxkbcommon-x11`). If they are installed outside the
default linker search path (for example under Homebrew on an immutable distro),
export `LIBRARY_PATH` to that library directory before building or testing.
