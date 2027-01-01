#!/usr/bin/env bash
set -euo pipefail

FLATPAK_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${FLATPAK_DIR}/.." && pwd)"

FLATHUB_REPO="flathub/com.sonarium.desktop"
MANIFEST="com.sonarium.desktop.yml"
VERSION="${1:?usage: update-flathub.sh <version>}"
TAG="v${VERSION#v}"
BRANCH="flathub/v${VERSION#v}"

echo "Bumping ${FLATHUB_REPO} to ${TAG}"
COMMIT="$(git -C "${REPO_ROOT}" rev-list -n1 "${TAG}")"
echo "Resolved ${TAG} to commit ${COMMIT}"

WORKDIR="$(mktemp -d)"
trap 'rm -rf "${WORKDIR}"' EXIT
git clone "https://x-access-token:${GH_TOKEN}@github.com/${FLATHUB_REPO}.git" "${WORKDIR}"
git -C "${WORKDIR}" checkout -b "${BRANCH}"
"${FLATPAK_DIR}/generate-sources.sh" "${WORKDIR}"
export TAG COMMIT
envsubst '$TAG $COMMIT' < "${FLATPAK_DIR}/${MANIFEST}.template" > "${WORKDIR}/${MANIFEST}"
git -C "${WORKDIR}" config user.name visadaking
git -C "${WORKDIR}" config user.email 309810744+visadaking@users.noreply.github.com
git -C "${WORKDIR}" add -A
git -C "${WORKDIR}" commit -m "Update to ${VERSION}"
git -C "${WORKDIR}" push origin "${BRANCH}"
GH_TOKEN="${GH_TOKEN}" gh pr create --repo "${FLATHUB_REPO}" --head "${BRANCH}" --base master \
  --title "Update to ${VERSION}" --body "Automated update to ${TAG}."
