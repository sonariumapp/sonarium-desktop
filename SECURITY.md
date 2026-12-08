# security

## reporting

do not open a public issue for a vulnerability. use the repository's private
security advisory form:

https://github.com/sonariumapp/sonarium-desktop/security/advisories/new

include the version, platform, steps to reproduce and impact. there is no bug
bounty. reports are handled by the maintainer.

## model

- no telemetry, analytics, crash reporting or accounts
- network requests go to the providers and registries the user enables
- the stream proxy blocks loopback/private upstream targets, enforces CORS for
  the app origins and applies the generated ad/tracker host blocklist
- sonarium jam binds to the lan only when enabled; pairing uses a short code,
  tokens are stored as hashes and query tokens are limited to the sse endpoint
- plugin code still runs in the app page with the plugin api. it is not
  sandboxed on desktop yet; install plugins only from the sonarium registry
- desktop builds are not signed or released yet. do not trust unofficial
  binaries

## known gaps

- no signed plugin metadata verification on desktop yet
- no encrypted local backup yet
- no sandbox/worker isolation for plugins
- the updater is disabled; there is no update channel

## scope

the desktop port is early. reports about the android app belong in
[sonariumapp/sonarium](https://github.com/sonariumapp/sonarium).
