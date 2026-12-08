---
trigger: always_on
---

# Nuclear Fork Release & Build Rules

## Build & Target Policy
- **Never build or update Windows `.msi` installers on GitHub Actions.** Keep the existing `.msi` on `v1.0.7` as-is and do not rebuild or refresh `.msi` for future releases.
- Build **Linux x86_64** (`.AppImage`, `.deb`, `.rpm` via `./scripts/build-local-appimage.sh --all-bundles`), **Windows `.exe` (NSIS)** (`./scripts/build-local-windows.sh`), and **Android ARM64 `.apk`** (signed with `/home/mustrafa/.android/debug.keystore`, SHA-256 `30e29865...`) **locally** on this machine and upload all 5 directly to GitHub Releases.
- Only let GitHub Actions (`multiplatform-release.yml`) build **`macos`** (Apple Silicon + Intel `.dmg`) and **`linux-arm64`**.
- **AUR note:** `update-aur.yml` (`nuclear-player-bin`) belongs to upstream `nukeop/nuclear`, not this fork (`ivan-petrovich1/nuclear-mobile`).

## Version Bump Checklist (before building)
Update all 4 places, then run `pnpm verify:fork`:
1. `packages/player/src-tauri/tauri.conf.json` (`"version"`)
2. `packages/player/src/stores/updaterStore.ts` (`CURRENT_RELEASE_VERSION`)
3. `packages/player/src/services/mobileEnhancements.ts` (`User-Agent: NuclearPlayer/<version>`)
4. `packages/player/fork-changelog.json` (prepend release entry)

## Local Android ARM64 APK Build Environment
```bash
export JAVA_HOME=/home/mustrafa/.local/jdk-21
export ANDROID_HOME=/home/mustrafa/.local/android-sdk
export NDK_HOME=$(ls -d /home/mustrafa/.local/android-sdk/ndk/* | head -n 1)
export PATH="$HOME/.cargo/bin:$HOME/.local/node/bin:$HOME/.local/share/pnpm:$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$PATH"
pnpm --filter @nuclearplayer/player tauri android build --apk --target aarch64
cp packages/player/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk dist-local/Nuclear-Mobile-Blank-arm64.apk
"$ANDROID_HOME"/build-tools/*/apksigner verify --print-certs dist-local/Nuclear-Mobile-Blank-arm64.apk
```

## GitHub Push & Release Upload on This Machine
- `gh` CLI is not installed; use `curl` against `api.github.com` / `uploads.github.com` for repo `ivan-petrovich1/nuclear-mobile`.
- `git credential fill` for `github.com` stores the PAT in the `username=` field (not `password=`):
  ```bash
  TOKEN=$(printf "protocol=https\nhost=github.com\n\n" | git credential fill 2>/dev/null | awk -F= '/^username=/{print $2}')
  AUTH=$(printf 'x-access-token:%s' "$TOKEN" | base64 -w0)
  git -c "http.https://github.com/.extraheader=AUTHORIZATION: basic $AUTH" push origin main vX.Y.Z
  ```
- Use `Authorization: Bearer $TOKEN` when creating the release and uploading the 5 `dist-local/Nuclear-*` assets.
