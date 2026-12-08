# privacy

sonarium desktop does not collect telemetry, analytics or crash reports. there
are no accounts and no sonarium cloud.

what leaves the device:

- provider requests you trigger (search, stream resolution, lyrics, artwork)
- plugin and theme registry checks against `sonarium-plugins` and
  `sonarium-themes` on git.cafe and github
- discord rich presence, only when enabled; it sends the current track to the
  local discord client, not to sonarium
- jam traffic, only while jam is enabled and paired on the local network

what stays local:

- library, playlists, favorites, history, downloads and settings
- the privacy/request log, when the desktop port gains one
- plugin data, unless a plugin sends it somewhere itself

the built-in host blocklist drops known ad and tracker hosts. the stream proxy
rejects loopback and private upstream targets so a page cannot use it as an
ssrf bridge.

desktop builds are not released yet. this note describes the code, not a
shipped product.
