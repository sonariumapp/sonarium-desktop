# mobile parity

what sonarium mobile already proves, and what the desktop port should take
from it. this is a working brief, not a claim that any row is done.

| area | mobile implementation | desktop target |
| --- | --- | --- |
| identity | sonarium name, lowercase copy, one accent red, Bricolage/DM Sans on the site | same name, copy and accent; desktop keeps its own window language |
| settings | `core.*` keys for playback, dsp, privacy, plugins, theme, downloads | read the same keys where semantics match; migrate unfamiliar keys instead of dropping them |
| plugins | `sonarium-plugins` registry, ed25519-signed `plugins.json`, pinned hashes, rollback guard, phase-1 sandbox | point at the same registry, verify the signature, keep hash pinning and rollback protection |
| themes | `sonarium-themes` registry plus curated themes | same registry and schema; do not fork the theme format |
| privacy | no telemetry, redacted local request log, strict offline at JS and Rust boundaries, adblock host list | same boundaries: native HTTP gate, no telemetry, privacy page |
| backups | argon2id + aes-256-gcm, zip of settings/playlists/queue/favorites/downloads/history | interoperable format where the data model matches; otherwise document the gap |
| audio | replaygain, 5-band eq, preamp, limiter, bit-perfect bypass; native media3 engine on android | replaygain and eq in the desktop audio graph; no android engine code |
| migration | spotify, deezer and apple music playlist import plugins | install the same plugins from the registry; no desktop-only importer |
| jam | http + sse remote control, token auth, loopback/lan rules | same protocol so the phone can drive the desktop |
| release | dual-abi universal apk, sha256, manifest, provenance, signed tags | signed linux/windows artifacts, checksums and manifest, no unsigned release |
| ui | flat mobile shell, settings tiles, no slop, 44 px targets | native-feeling desktop layout, keyboard and pointer first, same visual language |

## lyrics

desktop's `packages/player/src/services/mobileLyrics` mirrors mobile's engine
and the `sonarium-lyrics` contract: installed lyrics plugin first, then LRCLIB,
NetEase, Kugou and lyrics.ovh; same metadata cleanup and strict title/artist/
duration matching; NetEase `/api/search/get` + `/api/song/lyric` headers and
`pureMusic`/`nolyric`; lyrics.ovh title cleanup and response prefix stripping;
no lyrics/search URLs logged. downloads keep the same 8 second budget and
versioned `<key>.lyrics.json` payload, read before any network lookup. desktop
uses its own `SonariumDesktop/<version>` user agent to match the app build.
Genius is not in the automatic lookup chain; if ever added it is an explicit
open-in-browser action, not a background provider.

## non-goals

- copying android services, kotlin audio, or mobile-only navigation into the
  desktop app
- forking plugin or theme ids
- claiming distro, wayland or windows support before it is tested on hardware

## working rule

every desktop change should cite the mobile file it mirrors (or say why it
deliberately differs). when the mobile behavior is android-specific, keep the
product rule (privacy, offline, signed metadata) and drop the implementation.
