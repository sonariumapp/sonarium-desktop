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

## behavior

[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) (technical scope only, no politics, no harassment, stay neutral).

## downstream builds, forks and packages

sonarium is AGPL-3.0-only. you may modify and redistribute it under that
license. the license covers the code; it does not give you the right to
present a modified build as the official sonarium app or to send its
users to us for support.

any modified build, fork, prebuilt APK or downstream package must:

- **have its own identity:** use a distinct package name, app name, launcher
  label, icon, application id and install path. do not reuse the sonarium
  name, logo or `com.sonarium.app`. if you keep the name, the build is not
  an official sonarium build and will not be linked or supported here.
- **mark itself as modified:** show a dated modification notice in the app
  (about screen or startup) and in the package metadata, naming who modified
  it. do not remove or hide that notice. ship the AGPL-3.0-only license text
  and the complete corresponding source for the exact build.
- **install separately:** do not conflict with, replace or overwrite the
  official sonarium package unless the user explicitly chooses to swap them.
- **handle its own support:** route bugs to the fork's or package's own
  tracker and state clearly that sonarium does not support the build.
  modified-build reports sent to sonarium's tracker get closed and pointed
  back to this section.

official builds are only the ones published from this repository's release
workflow. anything else is a third-party build.
