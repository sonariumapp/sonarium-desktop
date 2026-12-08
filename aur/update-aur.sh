#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
TEMPLATE="${SCRIPT_DIR}/sonarium-desktop-bin/PKGBUILD.template"
WORK_DIR="/tmp/sonarium-aur-bin"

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

DEB_URL="https://github.com/nukeop/sonarium/releases/download/player@${VERSION}/Sonarium_${VERSION}_amd64.deb"

export PKGVER="${VERSION}"
export PKGREL
export SHA256SUM=$(curl -fSL "${DEB_URL}" | sha256sum | cut -d' ' -f1)

rm -rf "${WORK_DIR}"
mkdir -p "${WORK_DIR}"
envsubst '$PKGVER $PKGREL $SHA256SUM' < "${TEMPLATE}" > "${WORK_DIR}/PKGBUILD"
if [[ "$(id -u)" -eq 0 ]]; then
    useradd -m builduser 2>/dev/null || true
    chown -R builduser "${WORK_DIR}"
    su builduser -c "cd ${WORK_DIR} && makepkg --printsrcinfo > .SRCINFO"
else
    (cd "${WORK_DIR}" && makepkg --printsrcinfo > .SRCINFO)
fi

if [[ "${DRY_RUN}" == true ]]; then
    cat "${WORK_DIR}/PKGBUILD"
    echo "---"
    cat "${WORK_DIR}/.SRCINFO"
    exit 0
fi

AUR_REPO="/tmp/sonarium-aur-repo"
rm -rf "${AUR_REPO}"
git clone ssh://aur@aur.archlinux.org/sonarium-desktop-bin.git "${AUR_REPO}"
cp "${WORK_DIR}/PKGBUILD" "${WORK_DIR}/.SRCINFO" "${AUR_REPO}/"
cd "${AUR_REPO}"
git add PKGBUILD .SRCINFO
git diff --cached --quiet && { echo "Already up to date."; exit 0; }
git -c user.name="nukeop" -c user.email="noreply@sonariumplayer.com" \
    commit -m "Update to ${VERSION}-${PKGREL}"
git push origin master
