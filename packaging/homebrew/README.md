# homebrew

homebrew formula for sonarium desktop. the tap lives at
[sonariumapp/homebrew-tap](https://github.com/sonariumapp/homebrew-tap).

## install

```sh
brew tap sonariumapp/tap
brew install sonarium
```

linux x86_64 uses the prebuilt release tarball. macos and linux arm64 build
from source with Homebrew's rust toolchain.

## update the tap

`update-homebrew.sh` renders `sonarium.rb.template` with the release checksums
and pushes `Formula/sonarium.rb` to the tap. it reads the linux tarball and
source tarball from `dist/` when present and falls back to downloading them
from the GitHub release.

```sh
./packaging/homebrew/update-homebrew.sh --version 1.0.0-beta.1 --dry-run
./packaging/homebrew/update-homebrew.sh --version 1.0.0-beta.1
```

pass `--source-tar <path>` to use a local source tarball, `--no-push` to only
commit in the temporary tap clone, or set `GH_TOKEN` instead of relying on
`gh auth token`.

the release must contain `Sonarium-<version>-linux-x86_64.tar.gz`,
`sonarium-desktop-<version>.tar.gz` and the assets referenced by the formula.
