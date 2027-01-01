#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
TEMPLATE="${SCRIPT_DIR}/sonarium.rb.template"
TAP_REPO="sonariumapp/homebrew-tap"
FORMULA_PATH="Formula/sonarium.rb"
DIST="${SONARIUM_DIST_DIR:-${REPO_ROOT}/dist}"
VERSION=""
SOURCE_TAR=""
DRY_RUN=false
NO_PUSH=false
USAGE="Usage: $0 --version <version> [--source-tar <path>] [--dry-run] [--no-push]"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="$2"; shift 2 ;;
    --source-tar) SOURCE_TAR="$2"; shift 2 ;;
    --dry-run) DRY_RUN=true; shift ;;
    --no-push) NO_PUSH=true; shift ;;
    *) echo "${USAGE}"; exit 1 ;;
  esac
done
[[ -z "${VERSION}" ]] && { echo "${USAGE}"; exit 1; }

ASSET_VERSION="${VERSION#v}"
TAG="v${ASSET_VERSION}"
RELEASE_URL="https://github.com/sonariumapp/sonarium-desktop/releases/download/${TAG}"
LINUX_TAR="Sonarium-${ASSET_VERSION}-linux-x86_64.tar.gz"
SOURCE_TAR_NAME="sonarium-desktop-${ASSET_VERSION}.tar.gz"
export ASSET_VERSION

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

sha256_stream() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum | cut -d' ' -f1
  else
    shasum -a 256 | cut -d' ' -f1
  fi
}

LINUX_SHA256=""
if [[ -f "${DIST}/${LINUX_TAR}" ]]; then
  LINUX_SHA256="$(sha256_of "${DIST}/${LINUX_TAR}")"
elif [[ -f "${DIST}/SHA256SUMS.txt" ]]; then
  LINUX_SHA256="$(awk -v name="${LINUX_TAR}" '$2 == name { print $1; exit }' "${DIST}/SHA256SUMS.txt")"
fi
if [[ -z "${LINUX_SHA256}" ]]; then
  LINUX_SHA256="$(curl -fsSL --retry 3 "${RELEASE_URL}/${LINUX_TAR}" | sha256_stream)"
fi
[[ "${LINUX_SHA256}" =~ ^[0-9a-f]{64}$ ]] || { echo "invalid sha256 for ${LINUX_TAR}" >&2; exit 1; }

SOURCE_SHA256=""
if [[ -n "${SOURCE_TAR}" ]]; then
  [[ -f "${SOURCE_TAR}" ]] || { echo "source tarball not found: ${SOURCE_TAR}" >&2; exit 1; }
  SOURCE_SHA256="$(sha256_of "${SOURCE_TAR}")"
elif [[ -f "${DIST}/${SOURCE_TAR_NAME}" ]]; then
  SOURCE_SHA256="$(sha256_of "${DIST}/${SOURCE_TAR_NAME}")"
else
  WORK_SOURCE="$(mktemp)"
  if ! curl -fsSL --retry 3 -o "${WORK_SOURCE}" "${RELEASE_URL}/${SOURCE_TAR_NAME}"; then
    rm -f "${WORK_SOURCE}"
    echo "source tarball not found: ${RELEASE_URL}/${SOURCE_TAR_NAME}" >&2
    echo "upload ${SOURCE_TAR_NAME} to the release or pass --source-tar <path>" >&2
    exit 1
  fi
  SOURCE_SHA256="$(sha256_of "${WORK_SOURCE}")"
  rm -f "${WORK_SOURCE}"
fi
[[ "${SOURCE_SHA256}" =~ ^[0-9a-f]{64}$ ]] || { echo "invalid sha256 for ${SOURCE_TAR_NAME}" >&2; exit 1; }

export LINUX_SHA256 SOURCE_SHA256
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "${WORK_DIR}"' EXIT
envsubst '$ASSET_VERSION $LINUX_SHA256 $SOURCE_SHA256' < "${TEMPLATE}" > "${WORK_DIR}/sonarium.rb"

if [[ "${DRY_RUN}" == true ]]; then
  cat "${WORK_DIR}/sonarium.rb"
  exit 0
fi

if [[ -z "${GH_TOKEN:-}" ]] && command -v gh >/dev/null 2>&1; then
  GH_TOKEN="$(gh auth token)"
fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "GH_TOKEN is not set and gh is not authenticated" >&2
  exit 1
fi

git clone "https://x-access-token:${GH_TOKEN}@github.com/${TAP_REPO}.git" "${WORK_DIR}/tap"
mkdir -p "${WORK_DIR}/tap/$(dirname "${FORMULA_PATH}")"
cp "${WORK_DIR}/sonarium.rb" "${WORK_DIR}/tap/${FORMULA_PATH}"
cd "${WORK_DIR}/tap"
git add "${FORMULA_PATH}"
if git diff --cached --quiet; then
  echo "Homebrew formula is already up to date."
  exit 0
fi
git -c user.name="visadaking" -c user.email="309810744+visadaking@users.noreply.github.com" \
  commit -m "update sonarium to ${ASSET_VERSION}"
if [[ "${NO_PUSH}" == true ]]; then
  echo "Committed locally in ${WORK_DIR}/tap; not pushing."
  exit 0
fi
git push origin main
