#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
TEMPLATE="${SCRIPT_DIR}/sonarium-desktop-bin/PKGBUILD.template"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "${WORK_DIR}"' EXIT
VERSION=""
PKGREL=1
DRY_RUN=false
USAGE="Usage: $0 --version <version> [--pkgrel <pkgrel>] [--dry-run]"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="$2"; shift 2 ;;
    --pkgrel) PKGREL="$2"; shift 2 ;;
    --dry-run) DRY_RUN=true; shift ;;
    *) echo "${USAGE}"; exit 1 ;;
  esac
done
[[ -z "${VERSION}" ]] && { echo "${USAGE}"; exit 1; }

ASSET_VERSION="${VERSION#v}"
PKGVER="${ASSET_VERSION//-/_}"
TARBALL_URL="https://github.com/sonariumapp/sonarium-desktop/releases/download/v${ASSET_VERSION}/Sonarium-${ASSET_VERSION}-linux-x86_64.tar.gz"
export ASSET_VERSION PKGVER PKGREL
export BIN_SHA256="$(curl -fsSL --retry 3 "${TARBALL_URL}" | sha256sum | cut -d' ' -f1)"
[[ "${BIN_SHA256}" =~ ^[0-9a-f]{64}$ ]] || { echo "invalid sha256" >&2; exit 1; }

envsubst '$ASSET_VERSION $PKGVER $PKGREL $BIN_SHA256' < "${TEMPLATE}" > "${WORK_DIR}/PKGBUILD"
if [[ "$(id -u)" -eq 0 ]]; then
  useradd -m builduser 2>/dev/null || true
  chown -R builduser "${WORK_DIR}"
  su builduser -c "cd ${WORK_DIR} && makepkg --printsrcinfo > .SRCINFO"
else
  (cd "${WORK_DIR}" && makepkg --printsrcinfo > .SRCINFO)
fi

if [[ "${DRY_RUN}" == true ]]; then
  cat "${WORK_DIR}/PKGBUILD"; echo "---"; cat "${WORK_DIR}/.SRCINFO"; exit 0
fi

git clone ssh://aur@aur.archlinux.org/sonarium-desktop-bin.git "${WORK_DIR}/repo"
cp "${WORK_DIR}/PKGBUILD" "${WORK_DIR}/.SRCINFO" "${WORK_DIR}/repo/"
cd "${WORK_DIR}/repo"
git add PKGBUILD .SRCINFO
git diff --cached --quiet && { echo "Already up to date."; exit 0; }
git -c user.name="visadaking" -c user.email="309810744+visadaking@users.noreply.github.com" \
  commit -m "Update to ${ASSET_VERSION}-${PKGREL}"
git push origin master
