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
unreviewed generated code. a pull request is only considered when it is small,
discussed first, and understood, tested and owned by the person sending it. no
autonomous AI-agent contributions from new contributors. no vibecoded PRs.
AI-assisted contributions are welcome when you personally review, understand and
test the result and disclose the assistance in every commit with an
`Assisted-by: <tool or model>` trailer alongside your `Signed-off-by` trailer.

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
