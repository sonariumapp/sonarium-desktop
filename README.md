<div align="center">
  <img src="assets/sonarium.svg" width="120" alt="Sonarium logo" />
  <h1>sonarium desktop</h1>
  <p>desktop edition of sonarium for linux, windows, and macos — built on the nuclear backend</p>
</div>

**Sonarium Desktop** brings together the privacy-hardened [Sonarium](https://github.com/sonariumapp/sonarium) sound engine & plugin ecosystem with the full multi-platform desktop feature suite from [nuclear-mobile](https://github.com/ivan-petrovich1/nuclear-mobile), built on upstream [Nuclear](https://github.com/nukeop/nuclear) (`Tauri v2`).

## Features

- **Desktop-first player bar & workspaces**: Multi-column desktop library, collapsible Queue sidebar, SponsorBlock segment skipping, stream verification, custom title bar, MPRIS (`souvlaki` Linux media controls), Discord Rich Presence, MPD server, MCP server, and Sonarium Jam (`6`-digit PIN pairing + SHA-256 session auth).
- **Audio DSP & Output Engine**: 3-tab Sound Studio (`Tone & EQ`, `Engine & Fidelity`, `Effects & Studio`) with 5-band EQ + presets, preamp (`-12..+12 dB`), ReplayGain (`Off`/`Track`/`Album`), hard-knee tail limiter & clip light, bit-perfect/external-EQ bypass, AI/real-time Karaoke vocal remover, 8D spatial panner, soundscapes, crossfade, silence trimming, and A-B looping.
- **Discovery, Sync & Offline**: `Jump Back In` quick-resume shelf, `Library Health` scanner & local ID3/ReplayGain importer, multi-provider lyrics (`LRCLIB` & synced quote cards), M3U8 import/export, Custom Wallpapers, Spotify public playlist sync, local Wrapped analytics, and LAN Wi-Fi P2P sync with Android phones.
- **Sonarium ecosystem & privacy**: Wired to `sonarium-plugins` and `sonarium-themes` (`git.cafe` + GitHub mirror), SSRF/CORS stream proxy protection, `/media/` local file streaming, built-in adblocker, and adaptive frame/power-save mode.

## Building Locally

Requires Node >= 22, pnpm >= 12 (`corepack`), and Rust stable (`1.84+`).

```bash
pnpm install
```

### Run Desktop Dev Mode

```bash
pnpm dev
```

### Build Linux (`.AppImage`, `.deb`, `.rpm`) Locally (via `nuc-ubuntu`)

```bash
pnpm build:appimage:fast     # AppImage -> ~/Desktop/Sonarium-Desktop-x86_64.AppImage
pnpm build:linux:local        # AppImage, .deb, .rpm -> dist-local/
```

### Build Windows x64 Installer (`.exe`) Locally (via `cargo-xwin` + `makensis`)

```bash
pnpm build:windows:local      # NSIS setup -> dist-local/Sonarium-Windows-x64-setup.exe
```

## Credits

- [@visadaking](https://github.com/visadaking) & [sonariumapp/sonarium](https://github.com/sonariumapp/sonarium) — Sonarium identity, icons, `sonarium-plugins` & `sonarium-themes`, Sound Engine DSP upgrades, `mobileLyrics` multi-provider engine, adblock & SSRF/CORS hardening, Jam 6-digit pairing, `api.History`, M3U8 support, local scanner, and mobile/UI architecture.
- [ivan-petrovich1/nuclear-mobile](https://github.com/ivan-petrovich1/nuclear-mobile) — Desktop/mobile feature parity, `Sonarium Hub` (`Spotify Sync`, `P2P Sync`, `Wrapped`, `Offline & Tools`, `Audio DSP`), Linux/Windows local builder pipelines, self-updater, Custom Wallpapers, Karaoke AI, and Google TV D-pad enhancements.
- [nukeop/nuclear](https://github.com/nukeop/nuclear) — upstream Nuclear desktop music player & plugin SDK.
- [@jecka22lr](https://github.com/jecka22lr) — Android `MediaSession` synced lyrics metadata extras (`NotificationLyrics`) & hardware keypad navigation.

## License

[AGPL-3.0-only](LICENSE)
