# contributing

sonarium desktop is a personal fork while the port is early. the repository is
private, and unsolicited pull requests are not accepted.

## issues

use the sonarium issue tracker for product bugs and feature requests:
https://github.com/sonariumapp/sonarium/issues

include the desktop version, distribution, display server (wayland/x11), and a
short reproduction. logs are in the app data directory under `logs/`.

## pull requests

do not send drive-by refactors, dependency bumps, formatting-only changes, or
generated code. a pull request is only considered when it is small, discussed
first, and written by the person sending it. ai-generated or vibecoded
contributions are rejected.

## plugins and themes

the supported extension route is the plugin and theme registries, not patches
to the player:
- https://github.com/sonariumapp/sonarium-plugins
- https://github.com/sonariumapp/sonarium-themes

## rules

- agpl-3.0-only; do not add code with an incompatible license
- no telemetry, analytics, accounts or cloud services
- no new network calls without a privacy and failure story
- keep the desktop shell native to linux and windows, not a phone layout
- run type-check, tests and the build before asking for review

## security

do not open a public issue for a vulnerability. see [SECURITY.md](SECURITY.md).
