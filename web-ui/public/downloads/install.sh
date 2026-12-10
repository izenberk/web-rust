#!/usr/bin/env bash
# Verified remote installer for arlog v2.1.0 + Global Agent Skills bundle.
# Verifies SHA-256 against SHA256SUMS before extracting or writing any target files.
set -euo pipefail

BASE_URL="${BASE_URL:-}"
MODE="${MODE:-auto}"
BIN_DIR="${BIN_DIR:-${HOME}/.local/bin}"
SKILLS_DIR="${SKILLS_DIR:-${HOME}/.gemini/config/skills}"

FULL_ARCHIVE="arlog-v2.1.0-linux-x86_64-bundle.tar.gz"
SKILLS_ARCHIVE="agent-skills-v2.1.0.tar.gz"
MAX_SHA256SUMS_BYTES=8192
MAX_ARCHIVE_BYTES=3145728

while [[ $# -gt 0 ]]; do
  case "$1" in
    --base-url)
      BASE_URL="$2"
      shift 2
      ;;
    --mode)
      MODE="$2"
      shift 2
      ;;
    --bin-dir)
      BIN_DIR="$2"
      shift 2
      ;;
    --skills-dir)
      SKILLS_DIR="$2"
      shift 2
      ;;
    -h|--help)
      cat <<USAGE
Usage: install.sh --base-url https://<mission-control-host> [options]

Options:
  --base-url URL     Origin serving /downloads/* (or set BASE_URL env var)
  --mode MODE        auto | full | skills-only (default: auto)
  --bin-dir DIR      Target directory for arlog binary (default: ~/.local/bin)
  --skills-dir DIR   Target directory for global skills (default: ~/.gemini/config/skills)
USAGE
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if [[ -z "${BASE_URL}" ]]; then
  echo "ERROR: --base-url (or BASE_URL) is required, e.g. BASE_URL=https://your-host.example" >&2
  exit 2
fi

if [[ ! "${BASE_URL}" =~ ^https?://[A-Za-z0-9._:-]+$ ]]; then
  echo "ERROR: invalid BASE_URL format (expected scheme://host[:port]): ${BASE_URL}" >&2
  exit 2
fi

if [[ "${MODE}" == "auto" ]]; then
  os="$(uname -s)"
  arch="$(uname -m)"
  if [[ "${os}" == "Linux" && "${arch}" == "x86_64" ]]; then
    MODE="full"
  else
    echo "INFO: detected ${os}/${arch}; selecting portable skills-only archive (build arlog from source on non-Linux-x86_64)."
    MODE="skills-only"
  fi
fi

case "${MODE}" in
  full)
    TARGET_ARCHIVE="${FULL_ARCHIVE}"
    ;;
  skills-only)
    TARGET_ARCHIVE="${SKILLS_ARCHIVE}"
    ;;
  *)
    echo "ERROR: invalid --mode '${MODE}' (expected auto, full, or skills-only)" >&2
    exit 2
    ;;
esac

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

echo "==> Fetching SHA256SUMS from ${BASE_URL}/downloads/SHA256SUMS"
curl -fsSL --proto '=http,https' --max-filesize "${MAX_SHA256SUMS_BYTES}"   "${BASE_URL}/downloads/SHA256SUMS" -o "${TMP_DIR}/SHA256SUMS"

EXPECTED_LINE="$(awk -v f="${TARGET_ARCHIVE}" '$2 == f && NF == 2 { print; exit }' "${TMP_DIR}/SHA256SUMS")"
if [[ -z "${EXPECTED_LINE}" ]]; then
  echo "ERROR: SHA256SUMS does not contain an entry for ${TARGET_ARCHIVE}" >&2
  exit 1
fi
printf '%s\n' "${EXPECTED_LINE}" > "${TMP_DIR}/expected.sha256"

echo "==> Downloading ${TARGET_ARCHIVE}"
curl -fsSL --proto '=http,https' --max-filesize "${MAX_ARCHIVE_BYTES}"   "${BASE_URL}/downloads/${TARGET_ARCHIVE}" -o "${TMP_DIR}/${TARGET_ARCHIVE}"

echo "==> Verifying SHA-256 integrity"
(
  cd "${TMP_DIR}"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c --strict expected.sha256
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -c expected.sha256
  else
    echo "ERROR: neither sha256sum nor shasum found" >&2
    exit 1
  fi
)

mkdir -p "${TMP_DIR}/unpack"
tar -xzf "${TMP_DIR}/${TARGET_ARCHIVE}" -C "${TMP_DIR}/unpack"

EXTRACT_ROOT="$(find "${TMP_DIR}/unpack" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
if [[ -z "${EXTRACT_ROOT}" || ! -x "${EXTRACT_ROOT}/install.sh" ]]; then
  echo "ERROR: extracted archive missing executable install.sh" >&2
  exit 1
fi

if [[ "${MODE}" == "full" ]]; then
  "${EXTRACT_ROOT}/install.sh" --bin-dir "${BIN_DIR}" --skills-dir "${SKILLS_DIR}"
else
  "${EXTRACT_ROOT}/install.sh" --skills-dir "${SKILLS_DIR}" --skills-only
fi
