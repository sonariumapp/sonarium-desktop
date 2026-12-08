# player comparison: fooyin, foobar2000, MusicBee, AIMP

status: research note for sonarium desktop. no code changes. no commits.

method: official feature pages, official documentation, project metadata and source trees were read on 2026-12-08. no player was benchmarked for this note. where a vendor publishes no number, that is stated instead of guessed. third-party measurements are labelled.

why these four: they are the reference points for a local-first desktop player. fooyin is the closest open-source Linux peer. foobar2000 is the reference for metadata and DSP depth. MusicBee is the reference for all-in-one library management. AIMP is the reference for a polished, skinnable player with a strong batch-tools story and a real cross-platform attempt.

## 0. where sonarium desktop starts

sonarium desktop is not a blank app. it inherits nuclear's streaming-first shell, then adds sonarium's product rules. the gap to these four players is mostly the local-library spine, not visual polish.

| area | current desktop tree | consequence |
| --- | --- | --- |
| shell | Tauri 2, React, Zustand, TanStack Router and Query | good base for a native-feeling app, but the WebView sets a memory floor |
| audio | hidden `<audio>` element in `packages/hifi/src/Sound.tsx`; optional two-element crossfade in `packages/hifi/src/CrossfadeSound.tsx` | no native decode, no sample-accurate gapless, no exclusive output |
| playback control | `packages/player/src/services/playback/playbackManager.ts` and `packages/player/src/stores/soundStore.ts` | simple play/pause/finish, no preload of the next decoder |
| queue | one persisted list in `packages/player/src/stores/queue/` with stream candidates | no separate "play next" queue, no stop-after boundary |
| library | none. the only SQLite database is play history (`src-tauri/src/history/`, `migrations/history/`) | no scan, no index, no local search |
| playlists | JSON files plus an index (`services/playlistFileService/`), no M3U/M3U8 | no interop with other players, no playlist tabs |
| tags | no read or write path | no tag editor, no ReplayGain display, no artwork extraction |
| layout | fixed left nav, main view, right queue, bottom player (`routes/__root.tsx`, `stores/layoutStore.ts`) | one layout to maintain, but no library browser surface |
| keyboard | 9 commands in `shortcuts/commands.ts` | not a desktop keyboard model yet |
| plugins | arbitrary JS compiled and run with `new Function` in the main WebView (`services/plugins/PluginLoader.ts`), full SDK; store zip hash checked, folder install unchecked, registry unsigned | upstream convenience, not sonarium's store-only, signed-registry rule |
| network | updater, yt-dlp bootstrap, MCP, MPD, HTTP API, Discord modules exist; integrations default off in `services/coreSettings.ts` | attack surface and maintenance cost to audit before release |
| security | `csp: null` in `src-tauri/tauri.conf.json` | no content security policy for a UI that loads remote artwork and plugin code |

the mobile rules that constrain the desktop design:

- no telemetry, no accounts, no tracking (`sonarium-app/docs/privacy-network.md`).
- local files, downloads and lyrics cache should work offline where possible (`sonarium-app/DESIGN.md`).
- plugins are store-only: registry pinned, sha256 verified, no user-supplied code (`sonarium-app/DESIGN.md`).
- performance over feature count; the player, library, queue and search get attention first (`sonarium/AGENTS.md`).
- low RAM is a product rule, not an optimization pass.

the practical reading: borrow interaction models and data shapes. do not copy code, skin engines, plugin hosts or widget canvases. those are the parts with the highest maintenance cost.

## 1. fooyin

### what it is

fooyin is a GPL-3 C++23/Qt 6 desktop player. it decodes through FFmpeg, reads tags through TagLib, stores library data in SQLite through Qt SQL, and builds its window from widgets. it is developed on Linux and Windows, with macOS builds maintained but not yet official. its project metadata lists ALSA, PipeWire, FFmpeg, TagLib and Qt as themes, which matches the source tree's ALSA build option and Qt 6.8 minimum.

### what it gets right

- panel model: the main window is assembled from widgets. layouts store widget arrangement and widget configuration, and can be imported or exported. layout editing is a first-class mode, and widgets keep their own context menus and settings. `View -> Quick setup` changes layout, colour scheme and playlist presentation together.
- playlist model: playlists can be selected through tabs, a switcher, an organiser or a manager. standard playlists and autoplaylists coexist. the current playlist is explicitly not the same thing as the playlist containing the playing track, and `View -> Show playing track` returns to the playing context.
- playlist depth: per-playlist columns, presets and appearance; undo/redo for playlist edits; crop, deduplicate, remove unavailable; relative or absolute paths on export; auto-export to a folder; M3U/M3U8 import and export.
- library: indexed folders with extension include/exclude lists, scan for changes, unavailable-track handling, library tree groupings by artist/album/genre/year/folder, directory browser, recently played and recently added.
- queue: a real queue that is separate from playlist order. add to queue, queue to play next, remove from queue, reorder, drop tracks in, reverse, randomise, sort. the queue can survive restart, or be cleared on exit. "stop after this" is a separate boundary, not a queue entry.
- tag tools: built-in tag editor, Quick Tagger for configurable metadata actions, MusicBrainz lookup, artwork embed/download/export/extract, ratings, play counts and loved status.
- ReplayGain and DSP: ReplayGain playback and scanning; DSP chains with equaliser, resampling, tempo, pitch and rate; configurable fades and crossfades; gapless and bit-perfect playback claimed.
- search: a real query language, not just a substring box. field operators (`:`, `=`, `!=`, `>`, `<`), `AND`/`OR`/`XOR`/`NOT`, `PRESENT`/`MISSING`, date operators (`BEFORE`, `AFTER`, `SINCE`, `DURING`), sorting and `LIMIT`. the same syntax feeds autoplaylists.
- keyboard and integration: configurable application and global shortcuts, command-line playback, MPRIS, desktop notifications, sleep/display inhibition, scrobbling, Discord Rich Presence and run services.
- plugins: native plugins for widgets, decoders, tag readers, DSPs and integrations. this is a real extension surface, not a script hook.

### where it costs you

- the blank canvas is a product in itself. a new user can get lost, and every layout combination multiplies support and testing cost.
- FooScript is powerful and also a second language to document, debug and keep stable.
- the plugin API is young and moving. native C++ plugins are powerful, but they are not sandboxed and they raise the review burden.
- no device sync and no mobile handoff. it is a desktop library player, not an ecosystem.
- Linux is the strongest platform. Windows support exists, but WASAPI/ASIO parity with foobar2000 should not be assumed from the feature page.
- GPL-3 means code reuse would change sonarium's licensing posture. interaction ideas are still usable.

### sonarium read

fooyin is the best model for the separation sonarium lacks: playlist order, playback queue and playing context are three different things. copy that model, not the widget canvas. its query syntax is also a good target for a small, documented search subset. the full FooScript language is a later, optional tool.

## 2. foobar2000

### what it is

foobar2000 is proprietary freeware written in native C++. the Windows build is the reference, with 32-bit, 64-bit and ARM builds. macOS, Android and iOS builds exist. the current stable line is 2.26.x. it has no telemetry and no data collection on its official feature list.

### what it gets right

- layout: a splitter-based Default UI with a dedicated layout editing mode, plus the Columns UI component as an alternative panel host. panels include album list, playlist tree, console, quick search, waveform seekbar, lyrics and visualisations. the UI is assembled, not fixed.
- playlists: playlist tabs in the Default UI; playlist tree, playlist attributes and playlist push components extend organisation and publishing. playlists and the playback queue are distinct.
- library: media library with album list and filter views. the exact browser depends on the chosen UI. the component catalogue includes album list panels, SQL tree, quick search and media library viewers.
- tags: Properties edits all supported fields; Masstagger automates batch edits; MusicBrainz Tagger fills metadata; Quick Tagger sets configured values; External Tags adds tagging for non-taggable formats. the batch/metadata toolchain is the deepest of the four.
- ReplayGain: full support, including scanning, album/track modes, a ReplayGain DSP with smarter mode selection, and a True Peak scanner that can also write ReplayGain and loudness range.
- DSP: a real chain, not a single EQ. the component catalogue has multiple resamplers (SoX, r8brain, SRC, Speex, ART), graphic and parametric EQ, crossfeed, headphone/room correction, dither, convolver-style tools, VST 2/3 hosting, and utility DSPs. order matters and the chain is user-visible.
- output: WASAPI shared output, ASIO output, XAudio2, Microsoft Spatial Sound and UPnP MediaRenderer output are all components. gapless playback is a core feature. this is the most complete Windows output matrix of the four.
- formats and tools: broad decoder set, archives, CUE, audio CD ripping, converter, ABX comparator, file integrity checks, ReplayGain, DR meter.
- keyboard: fully customisable shortcuts, including global multimedia keys. command-line control exists.
- plugins: a C++ SDK and a very large component ecosystem. components are native DLLs with broad access. there is no meaningful sandbox.

### where it costs you

- the default experience is assembly required. a usable library browser, playlist management and tagging workflow often means choosing components and a UI.
- Windows is the centre of gravity. Linux means Wine, not a native build. that alone disqualifies it as sonarium's Linux baseline.
- the component ecosystem is a security and support surface. unsigned DLLs, old components and per-component quality variance are real costs.
- UI consistency is weak by design. different components draw different widgets and keyboard models.
- no first-party device sync. network playback and remote control exist through components, not a phone sync story.

### sonarium read

borrow the batch tag operations, the visible DSP chain and the output device matrix. do not borrow the component culture. sonarium cannot ship a player that needs five components before the library is usable, and it cannot ship unsigned native plugins under its privacy and store rules.

## 3. MusicBee

### what it is

MusicBee is proprietary freeware for Windows, written by one developer, Steven Mayall. the current line is 3.7.x. the plugin API is C#/VB.NET, plugins are `MB_*.dll`, and MusicBee runs as a 32-bit process on 64-bit Windows. that last detail is an architectural ceiling, not a detail.

### what it gets right

- layout: the window is divided into fixed regions: header, top panel, left sidebar, left main panel, main panel, right main panel, right sidebar, bottom panel and a floating window. Panels Configuration offers 21 elements across 9 locations, and elements can be stacked as tabs. per-tab overrides hide or show panels for the current tab.
- tabs: a tab is a saved view of the library, a playlist or another node. tabs can be pinned, navigation-locked, renamed and reordered. this is the cleanest "workspace tabs" model of the four.
- library: Music Library plus an Inbox for new files, folder views, album covers, album and tracks, tracks, artists and custom views. thumbnail browser, column browser, A-Z jumpbar and Music Explorer cover different browsing habits.
- playlists: static playlists, auto playlists and playlist mixers; folders can nest; import and export; playlist manager commands.
- queue: "Playing Tracks" is the queue. Queue Next and Queue Last insert into it, skipped tracks are marked, and Auto DJ can keep it filled. this is a modern library-first queue, not a separate foobar-style pending list.
- now playing: Playing Tracks panel, Now Playing Bar, Now Playing node, Now Playing Assistant, pop-up, compact player, mini player and Theater Mode. there is a surface for every window size.
- tags: the best all-in-one tag editor of the four. floating or docked; property, tag, artwork, lyrics and settings tabs; multi-value fields with a splitter; display artist; 16 custom tags; virtual tags; Tag Inspector for every raw tag; batch auto-tag by album or track through MusicBrainz and other providers; artwork search; lyrics.
- ReplayGain and per-track control: volume analysis and normalisation, per-track volume adjustment, per-track equaliser preset, start/end trim, skip silence, remember playback position, exclude from playback.
- DSP and output: 10-band or 15-band equaliser, DSP effects, upmix to 5.1, resampling, logarithmic volume, Winamp plugin support; WASAPI and ASIO output; gapless playback; DirectSound legacy mode.
- device sync: playlist and podcast sync, two-way audiobook sync, on-the-fly conversion for devices that do not support a format, Android and Windows Phone sync. this is the strongest device story of the four.
- keyboard: over 150 assignable commands, global hotkeys, command buttons built from the same command list.
- footprint: the vendor claims about 25-70 MB RAM with skins and add-ons, tested with a 200-album, roughly 3 GB library, and an installer under 10 MB. that is a vendor claim with its test conditions stated, not an independent benchmark.

### where it costs you

- Windows only. no supported Linux path; Wine is not a product target.
- 32-bit process and a C# plugin API. the plugin surface is broad but the address space and runtime are dated.
- closed source, one lead developer. bus factor and platform expansion are real risks.
- the UI is dense. the same flexibility that makes it powerful makes the first run noisy.
- device sync is excellent but expensive to maintain. format conversion, playlists, podcasts and two-way state are a product of their own.

### sonarium read

MusicBee is the model for the library as a place, not a search result. copy the Inbox idea, the pinned workspace tabs, the batch tag editor and the "one command list powers hotkeys and buttons" pattern. do not copy the skin engine, the 32-bit plugin host or device sync before the core player is solid.

## 4. AIMP

### what it is

AIMP is proprietary freeware from Artem Izmaylov's team. it has a long Windows history, a separate Android app, and an AIMP6 Linux beta that runs natively on GTK2 + Cairo instead of Wine. the Windows build uses the BASS audio library and 32-bit audio processing; 5.40 added 64-bit sample support. it is a player first and a file utility suite second, which is the opposite of fooyin's library-first shape.

### what it gets right

- sound engine: BASS-based, 32-bit processing, 64-bit samples in 5.40. the engine is the product's identity, not an afterthought.
- DSP and effects: 20-band equaliser plus reverb, flanger, chorus, pitch, tempo, echo, speed, bass, stereo enhancer and voice remover. DSP plugins can be chained, reordered by drag and drop, and individually bypassed. VST 2.4 hosting exists on Windows. the chain is visible and ordered, like foobar2000's, but with a friendlier default UI.
- ReplayGain: playback normalisation with peak-based and ReplayGain modes, logarithmic and loudness-compensated volume, and ReplayGain calculation in the tag editor for a track, an album or a group of albums. this is the cleanest "analyse and write tags in the same tool" workflow of the four.
- transitions: fade in/out, cross-mixing, pause between tracks, silence remover. AIMP treats transitions as a feature with knobs, not a hidden engine detail.
- gapless: AIMP advertises gapless, but the implementation is conditional. the lead developer states that the engine always outputs at the configured sample rate and bit depth because crossfading and gapless need it, and that native DSD is not supported (PCM only). an independent listening test found the audible result was crossfade overlap rather than sample-accurate gapless. the lesson is to separate gapless from crossfade in the product, the settings and the tests.
- output: DirectSound, ASIO, WASAPI and WASAPI Exclusive. device selection, sample rate, bit depth, channel layout and buffer are exposed. this is a Windows audiophile surface comparable to foobar2000's, with a simpler UI.
- playlists: multiple playlists, tabs, grouping, undo, playback progress per playlist, "insert after current" that respects shuffle, batch export, remove missing files, smart playlists based on the library database or on folders, and search across all open playlists.
- library: a music library with a grouping tree, marks, playback statistics and bookmarks. it is less flexible than MusicBee's views but more guided than foobar2000's component assembly.
- queue: AIMP's own tutorial draws the clearest line of any player between old-school playlist-based players and library-based players. in the old-school model, the queue is a temporary list that overrides playlist order and empties as it plays. in the library model, the playing queue is the playlist. AIMP supports both habits, which is why its queue documentation is worth copying conceptually.
- tag editor: ID3v1, ID3v2, APE, Vorbis, WMA and M4A; group edits; rename and sort by template; auto-numbering; fill tags from filename; transliteration and case changes; ReplayGain calculation; BPM calculation; chapter/CUE editor; undo in the advanced editor. this is a utility suite, not a single dialog.
- UI and skins: Charm, Bliss 4K and Pandemic skins, a skin editor, user skin catalogue, 4K/HiDPI support, scaling and brightness controls. importantly, skins change appearance, not the panel model. that is a healthier boundary than a free-form layout canvas.
- hotkeys and integration: global hotkeys, system tray, shell integration, portable install, scheduler, scrobbling, cloud sources (OneDrive, Google Drive, Dropbox, WebDAV), internet radio with stream capture, podcasts, and a multi-threaded audio converter with CUE output and CD grabbing.
- Linux direction: AIMP6 is a real native port, but the platform matrix is explicit that Linux loses old AIMP/Winamp/Sonique plugins, AIMP5 plugins, DSP/VST plugins and TAK playback. skins, global hotkeys and file associations remain. this is the most honest cross-platform trade-off statement of the four.
- footprint: AIMP does not publish a RAM figure. a 2026 independent review reports under 20 MB of RAM, and older independent tests are in the same 10-20 MB band. the installer is roughly 16-18 MB. treat these as third-party observations, not a specification, and measure the AIMP6 Linux build separately because it is new.

### where it costs you

- the Windows experience is the real one. the Linux port is a beta with a reduced plugin and DSP surface.
- the skin engine is a large custom UI stack. it delivers identity, but it also means custom drawing, scaling bugs and accessibility risk.
- the default settings are opinionated. independent reviews have criticised default dithering or anti-clipping and a transition path that can blur track boundaries.
- the library is not the strongest part. users report slow change detection and a dense grouping tree compared with foobar2000.
- the utility suite (converter, CD grabber, radio capture, scheduler) is a lot of surface to maintain. it is valuable to AIMP's audience, but it is not sonarium's first job.

### sonarium read

AIMP is the best model for three things: a queue explainer that respects both playlist-first and library-first users, a batch tag editor that also owns ReplayGain analysis, and a skin system that changes appearance without changing the panel model. copy those boundaries. skip the 20-band EQ, the effect rack and the converter before the core player is trustworthy.

## 5. comparison on the axes that matter

### product shape

| axis | fooyin | foobar2000 | MusicBee | AIMP |
| --- | --- | --- | --- | --- |
| platform and stack | C++23/Qt 6.8, FFmpeg, TagLib, SQLite, GPL-3; Linux and Windows first | native C++, proprietary; Windows first, macOS/Android/iOS | C#/.NET, proprietary, Windows only, 32-bit process | native C++, proprietary; Windows, Android, AIMP6 Linux beta (GTK2/Cairo) |
| UI model | widget canvas with saved layouts and layout editing | splitter layout editing, Default UI or Columns UI panels | fixed regions with 21 configurable elements, stackable and per-tab overrides | skinnable main window, fixed player/library/playlist surfaces, compact and mini modes |
| playlist model | tabs, switcher, organiser, manager; standard plus autoplaylists | playlist tabs; playlist tree and attributes via components | static, auto and mixer playlists; folders; workspace tabs | multiple playlists, tabs, grouping, smart playlists, undo |
| queue | separate queue with add/next/reorder/persist and stop-after | playback queue plus stop-after components | Playing Tracks is the queue; queue next/last, Auto DJ | temporary queue that overrides playlist order, plus library-first playing queue |
| library | indexed folders, tree groupings, directory browser, recent views | media library plus album list/filter, browser depends on components | library, Inbox, many views, thumbnail/column browser, Music Explorer | library with grouping tree, bookmarks, pinned subfolders, smart playlists |
| tags | editor, Quick Tagger, MusicBrainz, artwork | Properties, Masstagger, MusicBrainz Tagger, Quick Tagger, External Tags | deepest all-in-one editor, multi-value, virtual tags, Tag Inspector, auto-tag | batch editor, templates, auto-number, RG, BPM, chapters, undo |
| ReplayGain | playback and scan | full, album/track, DSP override, True Peak | volume analysis, normalisation, per-track adjustment | playback normalisation and scan in tag editor |
| DSP | EQ, resample, tempo, pitch, rate, plugin DSPs | deep chain: resamplers, EQ, crossfeed, VST, utilities | 10/15-band EQ, effects, upmix, resample, Winamp plugins | 20-band EQ, effects rack, DSP chain, VST on Windows |
| gapless | claimed, bit-perfect claimed | core feature | core feature | advertised, but tied to resampling and transition settings; verify |
| outputs | device configuration; ALSA build option; PipeWire in project metadata | WASAPI, ASIO, XAudio2, Spatial, UPnP | WASAPI, ASIO, DirectSound | DirectSound, ASIO, WASAPI, WASAPI Exclusive |
| device sync | none | none first-party; UPnP/remote via components | strongest: playlists, podcasts, audiobooks, transcode | playlist file transfer; no first-party device sync |
| lyrics and artwork | built-in lyrics, artwork tools | components (OpenLyrics, Lyric Show, artwork panels) | built-in lyrics panel, artwork search and tagging | lyrics and artwork fields in tag editor; radio capture |
| search | full query language shared with autoplaylists | media library search, quick search components | search box, custom search, filters | search across open playlists, library grouping |
| keyboard | app and global shortcuts, command line | fully customisable, global multimedia keys | 150+ commands, global hotkeys, command buttons | global hotkeys, shell integration |
| plugins | native C++ plugins for widgets/decoders/tags/DSP | C++ SDK, very large component ecosystem | C# `MB_*.dll`, 32-bit, docking panels | AIMP/Winamp/VST on Windows; Linux drops DSP/VST and old plugins |
| published footprint | none | none | 25-70 MB RAM vendor claim; installer under 10 MB | no official RAM; independent review under 20 MB; installer 16-18 MB |

### the axes for sonarium desktop

| axis | best reference | sonarium desktop today | what it must do |
| --- | --- | --- | --- |
| RAM and CPU | AIMP and foobar2000 are native and small; MusicBee publishes a measured claim | Tauri/WebKit sets a much higher floor; the mobile debug build measured about 500 MB combined PSS, mostly WebView, and the desktop build is unmeasured | measure the desktop baseline before promising a budget; keep library rows out of JS memory; avoid a second WebView per panel or plugin |
| startup | all four native players avoid WebView boot | no published desktop startup measurement | measure cold and warm start with the same library; keep the startup path free of scan work |
| Linux native feel | fooyin is the strongest; AIMP6 is a real but reduced beta; foobar2000 is Wine-only; MusicBee has no Linux build | Tauri uses WebKitGTK, GTK dialogs, MPRIS through souvlaki; Wayland and tray work is still a target, not a proven result | test Wayland and X11, MPRIS, file dialogs, tray and media keys on real distros before claiming support |
| Windows native feel | foobar2000 and MusicBee are the reference; AIMP is close | Tauri uses WebView2; the Windows mixer and media controls have some native hooks | do not claim WASAPI exclusive or ASIO parity without a native output path |
| local-library depth | MusicBee for all-in-one, foobar2000 for metadata/DSP, fooyin for Linux library/search | no scan, no tags, no ReplayGain, no local search | build the index first; the UI without the index is a shell |
| plugin extensibility | foobar2000 by breadth, fooyin by open native API | arbitrary JS in the main WebView with full SDK access, a hash-checked zip and an unsigned remote registry | either gate it to the signed store with a permission manifest and isolation, or do not ship third-party plugins |
| accessibility | MusicBee and foobar2000 are keyboard-complete; Qt gives fooyin standard roles; AIMP's custom skin drawing is the risk case | React can expose ARIA, but the app suppresses the context menu and has 9 shortcuts; keyboard coverage is incomplete | make the command layer and focus model part of the player, not a later audit |
| maintenance cost | foobar2000 is stable but proprietary; MusicBee is one developer; AIMP carries skins, plugins and utilities; fooyin carries a Qt plugin API | upstream nuclear merge cost plus a Linux packaging matrix (AppImage, Flatpak, deb, rpm, Nix, AUR, Void, Gentoo) | every borrowed feature needs an owner and a test surface; prefer data models over code reuse |

the ranking that matters for this product:

1. playback correctness and output control
2. library index and browsing
3. playlist and queue semantics
4. tags and ReplayGain
5. everything else

that is the opposite of AIMP's shape (player plus utilities) and closer to fooyin's shape (player plus library), with MusicBee's tag editor as the model for step 4.

## 6. adopt, adapt, skip

each decision names a milestone from section 7. effort is relative: S is under a week, M is one to three weeks, L is four or more weeks. these are planning estimates, not commitments.

### adopt

**a1. split playlist order, playback queue and playing context.**
source: AIMP's queue tutorial and fooyin's queue model. AIMP explains why both habits exist; fooyin implements the queue as a first-class list with queue-next, reorder, persistence and stop-after.
milestone: m3.
sketch: `packages/player/src/stores/queue/` gets a `queueNext` slice that inserts after the current item but keeps the source order; `QueueItem` carries `origin` and `insertedAt`; `ConnectedQueuePanel` renders "next" and "later" sections; `shortcuts/commands.ts` gets `queue.next`, `queue.last`, `queue.stopAfter`. no new audio element, no new WebView.
low-RAM risk: none if the queue stays a list of ids plus metadata. do not preload artwork for the whole queue.

**a2. playlist tabs and a playlist manager.**
source: fooyin's tabs/switcher/organiser, MusicBee's pinned workspace tabs, AIMP's multiple playlists.
milestone: m6.
sketch: `packages/player/src/stores/playlistTabsStore.ts` stores open playlist ids, active id and order; `views/Playlists/` renders a `PlaylistTabs` strip above the current detail view; TanStack Router keeps the active tab in a search param so reload restores it; the existing card grid stays as the manager. drag to reorder, middle-click to close, pin the playing playlist.
low-RAM risk: only the active playlist is materialised; virtualise rows and do not keep every tab's track list in React state. one `<audio>` element total.

**a3. a real library index and tree.**
source: fooyin's indexed folders and tree groupings, MusicBee's Navigator and views, AIMP's grouping tree.
milestone: m4 and m5.
sketch: new `src-tauri/src/library/` with `scan.rs` (`walkdir`, `lofty` for tags, `rayon` with a bounded thread pool), `index.rs` (`sqlx` SQLite, FTS5 table), `query.rs` (paging and filters), `watch.rs` (`notify`). migrations under `src-tauri/migrations/library/`. commands: `library_scan_start`, `library_scan_cancel`, `library_page`, `library_stats`. UI: `views/Library/` with a tree, album grid and track table, all paged through `@tanstack/react-virtual`.
low-RAM risk: this is the feature most likely to break the rule if the whole library is sent to the WebView. page at the Rust boundary, cap page size, stream scan progress, and keep artwork thumbnails on disk with a bounded cache.
privacy: scanning is local. do not fingerprint or upload anything. cover extraction stays local.

**a4. ReplayGain read at playback, scan in the library tool.**
source: all four. AIMP's tag editor is the best model for "analyse and write in one place"; foobar2000's album/track modes and True Peak scanner are the reference for correctness.
milestone: m2 for playback, m8 for scanning.
sketch: `src-tauri/src/audio/replaygain.rs` reads `REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_ALBUM_GAIN`, peak and the R128 equivalents through `lofty`; playback applies gain plus a preamp and a clip guard. scan decodes with `symphonia`, measures with `ebur128`, writes tags with `lofty`, and records results in SQLite so a cancelled scan can resume.
low-RAM risk: scan one file at a time or a small bounded batch, never the whole album in memory. do not keep decoded PCM buffers after analysis.
privacy: ReplayGain is local analysis. no AcoustID/fingerprint lookup in v1.

**a5. a batch tag editor with undo.**
source: MusicBee's tag editor and Tag Inspector, AIMP's group editing, templates, auto-numbering and undo.
milestone: m7.
sketch: `src-tauri/src/tags/{read,write}.rs` using `lofty`; `tags_update` takes a patch plus the file's expected mtime/size, rejects conflicts, writes atomically, and records an undo journal in SQLite. UI: `packages/ui/src/components/TagEditor/` as a docked drawer; multi-select shows mixed fields blank with an explicit "apply to all" checkbox; fields: title, artist, album artist, album, track/disc number, year, genre, comment, artwork. no raw tag inspector in v1.
low-RAM risk: read/write one file at a time; do not load embedded artwork into the list. privacy: no auto-tag network call by default. MusicBrainz lookup is an explicit per-album action with a preview.

**a6. a command registry that powers hotkeys, buttons and the palette.**
source: MusicBee's 150+ command list and command buttons, foobar2000's keyboard model, AIMP's global hotkeys.
milestone: m10.
sketch: replace the 9-entry `COMMANDS` map with a typed registry that carries id, label, scope, default key, and availability. `useShortcut` reads from it; a `CommandPalette` renders the same list; `tauri-plugin-global-shortcut` is optional and off by default. focus rings, `aria-keyshortcuts`, and a visible keyboard help view come from the same metadata.
low-RAM risk: none. accessibility benefit is the point.

### adapt

**b1. smart playlists as a small query language, not FooScript.**
source: fooyin's autoplaylists and query syntax, MusicBee's auto playlists, AIMP's smart playlists.
milestone: m9, after the library index.
sketch: parse a documented subset (`artist:`, `album:`, `genre:`, `year:`, `rating:`, `added:`, `is:local`, `is:downloaded`) into a SQL WHERE builder in `library/query.rs`; store the query and sort as JSON; run it against SQLite, not in the WebView. add `SORT` and `LIMIT` only.
low-RAM risk: run queries in SQLite with a limit; never materialise a smart playlist into JS.

**b2. layout presets, not a free-form widget canvas.**
source: fooyin's saved layouts and MusicBee's panel presets are useful; foobar2000's splitter editing is the warning.
milestone: after m5.
sketch: keep the existing three-pane shell and add three presets: library focus, now playing focus, compact. store them in `layoutStore` as named grid configurations; no drag-anywhere docking, no per-widget plugin panels. the theme registry changes tokens only.
low-RAM risk: a free canvas invites per-panel WebViews and duplicate lists. presets avoid that.
privacy: no change.

**b3. an output device panel with honest capability reporting.**
source: AIMP's device/sample-rate/buffer panel, foobar2000's WASAPI/ASIO matrix.
milestone: m1, then m2.
sketch: `src-tauri/src/audio/output.rs` enumerates devices through `cpal` on Linux and Windows; reports backend, sample rate, channels and whether exclusive mode is available. the first release can keep Web Audio output and only display the device; a native engine comes later behind the same interface. never label a Web Audio path "bit-perfect".
low-RAM risk: enumeration is cheap; do not keep an idle native audio stream open.

**b4. skins as themes, not a skin engine.**
source: AIMP's skin catalogue is attractive, but its custom drawing is the accessibility and maintenance risk. sonarium already has a theme registry and token schema.
milestone: ongoing, no new milestone.
sketch: `packages/themes` and `sonarium-theme-registry` remain the only theme surface. a theme changes colour, type scale and radius tokens, not window structure or control drawing.
low-RAM risk: none. maintenance benefit is large.
privacy: themes are static JSON; no remote code.

### skip

| skip | why | what would violate a rule |
| --- | --- | --- |
| device sync, podcast sync, two-way audiobook state | MusicBee's best feature is also a second product: conversion, device databases, conflict resolution, platform quirks | adds a background service and storage churn; low-RAM risk and large maintenance surface |
| CD ripping, audio converter, radio capture, scheduler | AIMP and foobar2000 do these well; they are utilities, not the player | pulls in codecs, external binaries and long-running jobs; not core to local playback |
| internet radio and podcasts as core | AIMP and MusicBee support them, but sonarium's first job is local files, downloads, playlists and lyrics | network surface and metadata providers grow the privacy review |
| full skin engine and free-form widget canvas | AIMP and fooyin show the cost: custom drawing, layout support, accessibility drift | a second UI toolkit inside the app; per-panel WebViews would break the RAM rule |
| VST/Winamp/AIMP plugin hosts | foobar2000 and AIMP support them on Windows; AIMP6 Linux drops them | native code with full process access conflicts with the store-only, hash-pinned plugin rule |
| 20-band EQ and effect rack by default | AIMP's rack is fun, but sonarium mobile already has a 5-band EQ, preamp and limiter; more bands are not the bottleneck | DSP nodes and UI cost for a feature most users will not tune; keep advanced DSP opt-in |
| DSD, native DSD, 384 kHz upsampling | AIMP's own developer says the engine works in PCM and DSD is converted; foobar2000 needs components | CPU and buffer cost, plus false bit-perfect claims; skip until there is a measured demand and a native path |
| cloud sources (OneDrive, Google Drive, Dropbox, WebDAV) | AIMP and MusicBee support them; sonarium is local and download first | account tokens and network calls conflict with the privacy rule; a WebDAV plugin can be considered later |
| auto-tag and artwork fetch by default | MusicBee and AIMP make it easy, but it sends artist/title/album to a third party | default network calls violate the privacy rule; make it explicit, previewed and off by default |
| telemetry, crash reporting, accounts | none of the four need it; sonarium forbids it | direct violation |
| plugin auto-update from a remote unsigned registry | upstream nuclear does this; sonarium mobile does not | remote code execution and unreviewed changes; use the signed registry and pinned hashes |

## 7. first 10 milestones

order is deliberate: playback, library, playlists and tags before extras. the plugin trust gate is a release blocker, not a feature milestone.

| # | milestone | outcome | effort | depends on | borrowed from |
| --- | --- | --- | --- | --- | --- |
| m1 | audio ownership decision and output diagnostics | one page decision: keep Web Audio for v1 or move to a Rust engine; device list, backend, rate, channels, exclusive availability visible | S | none | AIMP output panel, foobar2000 WASAPI/ASIO matrix |
| m2 | gapless, crossfade and ReplayGain playback | next track is preloaded and trimmed; crossfade is a separate optional path; track/album gain applied with preamp and clip guard | M | m1 | fooyin gapless, foobar2000 ReplayGain, AIMP transition lesson |
| m3 | queue v2 | play next, queue last, remove, reorder, stop after, queue survives restart; playlist order unchanged | S | m2 | AIMP queue tutorial, fooyin queue |
| m4 | library index v1 | folder scan, tag read, SQLite index, FTS5, incremental update, cancel and resume | M | none | fooyin library, MusicBee library, AIMP grouping |
| m5 | library browser v1 | artist/album/track tree, album grid, track table, virtualised and paged | M | m4 | MusicBee Navigator, fooyin tree, AIMP grouping tree |
| m6 | playlist tabs and file interop | open/pin/reorder tabs; M3U/M3U8 import/export; existing JSON stays compatible | M | m5 | fooyin tabs, MusicBee pinned tabs, AIMP playlists |
| m7 | tag editor v1 | edit core fields on one or many tracks, conflict check, atomic write, undo journal | M | m4 | MusicBee tag editor, AIMP batch editor |
| m8 | ReplayGain scan | track and album analysis from the tag editor; results written as tags and cached in SQLite | S | m2, m7 | AIMP tag editor, foobar2000 RG |
| m9 | local search v1 | FTS search plus a small field syntax; results page, not a new library copy | S | m4, m5 | fooyin query syntax, MusicBee search, AIMP playlist search |
| m10 | command layer and accessibility pass | one registry powers hotkeys, buttons, palette and help; focus rings and ARIA names verified | S | m3, m6 | MusicBee commands, foobar2000 keyboard, AIMP global hotkeys |

### release gate: plugin trust

this is not one of the ten. it blocks any release that ships third-party plugins.

- current tree: `PluginLoader.ts` reads a package, compiles it, and runs it through `new Function` in the main WebView with the full `NuclearPluginAPI`. the zip sha256 is checked in `pluginDownloader.ts`, but the expected hash comes from an unsigned remote registry (`pluginMarketplaceApi.ts`), and there is no permission manifest.
- target: verify `plugins.json` signature (ed25519), verify the zip sha256, require a permission manifest, and load plugin UI in a sandboxed iframe or a worker with a message API. remove the arbitrary folder install or hide it behind a developer flag.
- privacy: a plugin can make its own network requests today. a permission manifest must declare network hosts, and the native HTTP gate must enforce them.
- low RAM: one sandbox per active plugin, unloaded when the view closes. no persistent plugin WebViews.

## 8. how to measure before claiming

the numbers in this note are not a benchmark. run these before setting a budget.

- Linux startup: `/usr/bin/time -v ./sonarium` for wall time and max RSS; repeat cold and warm. record the WebKit child processes separately.
- Linux memory: `ps -o rss= -p <pid>` for the app, plus `smem -P sonarium` or `ps_mem` for the process tree while idle, playing one track, scanning 10k files and scanning 50k files.
- Linux CPU: `pidstat -p <pid> 1` during playback, seek, search and scan. do not report a single instantaneous sample.
- Windows: `Measure-Command { Start-Process ... }` for startup, `Get-Process` for working set, and separate WebView2 child processes. use the same library and the same output device.
- library workloads: 1k, 10k and 50k tracks; local FLAC and MP3; one folder with long paths; a disconnected drive; a file changed during scan.
- tag workloads: 1 file, 100 files, an album with mixed formats, a read-only file, a file changed during edit.
- playback workloads: gapless album, crossfade album, 44.1/16, 48/24, 96/24, a track with ReplayGain tags and one without, a device rate mismatch.
- accessibility: keyboard-only pass, screen reader pass on the library, player bar, queue, tag editor and dialogs, 200% scale, light and dark themes.

acceptance rule: compare against the current desktop build on the same machine, not against AIMP or foobar2000. a native player's footprint is a reference, not a target for a WebView app.

## 9. sources

official docs and feature pages:

- fooyin features: https://fooyin.org/features
- fooyin interface and layout: https://docs.fooyin.org/en/latest/quick-start/interface.html
- fooyin playlists: https://docs.fooyin.org/en/latest/playlists/working-with-playlists.html
- fooyin playback queue: https://docs.fooyin.org/en/latest/playlists/playback-queue.html
- fooyin library browsing: https://docs.fooyin.org/en/latest/library/browsing-library.html
- fooyin search syntax: https://docs.fooyin.org/en/latest/library/searching-library.html
- fooyin repository and README (C++/Qt, FFmpeg, TagLib, GPL-3): https://github.com/fooyin/fooyin
- foobar2000 overview and feature list: https://www.foobar2000.org/
- foobar2000 Windows downloads: https://www.foobar2000.org/windows
- foobar2000 component catalogue: https://www.foobar2000.org/components
- foobar2000 SDK: https://www.foobar2000.org/SDK
- foobar2000 layout editing documentation: https://wiki.hydrogenaudio.org/index.php?title=Foobar2000:Layout_Editing_Mode
- MusicBee official features and footprint claim: https://getmusicbee.com/
- MusicBee FAQ (one developer, 32-bit, Inbox): https://getmusicbee.com/help/faq
- MusicBee plugin API: https://getmusicbee.com/help/api/
- MusicBee panel anatomy: https://musicbee.fandom.com/wiki/The_Anatomy_of_MusicBee
- MusicBee tabs: https://musicbee.fandom.com/wiki/Tabs
- MusicBee Playing Tracks and queue behaviour: https://musicbee.fandom.com/wiki/Playing_Tracks
- MusicBee Now Playing preferences: https://musicbee.fandom.com/wiki/Now_Playing_Preferences
- MusicBee hotkeys: https://musicbee.fandom.com/wiki/Hotkeys
- MusicBee tagging: https://musicbee.fandom.com/wiki/Tagging
- MusicBee auto-tagging: https://musicbee.fandom.com/wiki/Auto-Tagging
- MusicBee playlists: https://musicbee.fandom.com/wiki/Playlists
- MusicBee playback modes: https://musicbee.fandom.com/wiki/Playback
- AIMP PC features: https://aimp.ru/?do=features&os=desktop
- AIMP playback queue tutorial: https://aimp.ru/blogs/?p=1589
- AIMP 5.30 release notes (DSP chain and VST): https://aimp.ru/blogs/?p=1360
- AIMP PC changelog (5.40: 64-bit samples, silence removal, playlist undo): https://aimp.ru/?do=changelog&os=desktop
- AIMP6 platform matrix (Linux drops DSP/VST and old plugins): https://aimp.ru/blogs/?p=1523
- AIMP forum statement on PCM-only output and resampling for gapless/crossfade: https://aimp.ru/forum/index.php?topic=77097.0
- AIMP independent footprint review (under 20 MB): https://www.commentcamarche.net/image-son/audio/39345-aimp
- AIMP independent gapless listening test (crossfade overlap): https://absolutelybaching.com/technical-articles/music-players-for-windows-a-comparative-review/aimp

sonarium internal references:

- `sonarium/AGENTS.md` (product and review rules)
- `sonarium/antislop.md` (writing and UI filter)
- `sonarium-app/DESIGN.md` (identity, privacy, plugin and offline rules)
- `sonarium-app/docs/privacy-network.md` (no telemetry, outbound destinations)
- `sonarium-app/docs/offline-and-plugins.md` (downloads, plugin distribution)
- `sonarium-app/docs/playback-design.md` (webview audio, native engine)
- `sonarium-app/docs/resource-measurements.md` (mobile debug memory and startup)
- `sonarium-desktop/README.md` (Linux targets, GStreamer, MPRIS)
- `sonarium-desktop/docs/mobile-parity.md` (parity brief)
- `sonarium-desktop/packages/hifi/src/Sound.tsx`, `CrossfadeSound.tsx`
- `sonarium-desktop/packages/player/src/services/playback/playbackManager.ts`
- `sonarium-desktop/packages/player/src/services/coreSettings.ts`
- `sonarium-desktop/packages/player/src/shortcuts/commands.ts`
- `sonarium-desktop/packages/player/src/services/plugins/PluginLoader.ts`
- `sonarium-desktop/packages/player/src-tauri/src/lib.rs`, `db.rs`, `history/`
- `sonarium-desktop/packages/player/src-tauri/tauri.conf.json`
