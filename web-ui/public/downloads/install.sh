#!/usr/bin/env bash
# Verified remote Bash installer for Global Agent Skills v2.3.2
# (5 Sequential Phases + 1 Cross-Cutting arlog-ops v2.3 skill).
# Enforces HTTPS by default and verifies SHA-256 against SHA256SUMS before unpacking.
set -euo pipefail

BASE_URL="${BASE_URL:-https://izenberk.com}"
MODE="${MODE:-skills-only}"
SKILLS_DIR="${SKILLS_DIR:-${HOME}/.gemini/config/skills}"
ALLOW_INSECURE_HTTP=0

SKILLS_ARCHIVE="agent-skills-v2.3.2.tar.gz"
MAX_SHA256SUMS_BYTES=8192
MAX_ARCHIVE_BYTES=3145728

require_value() {
  if [[ $# -lt 2 || -z "$2" ]]; then
    echo "ERROR: $1 requires a value" >&2
    exit 2
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --base-url)
      require_value "$@"
      BASE_URL="$2"
      shift 2
      ;;
    --mode)
      require_value "$@"
      MODE="$2"
      shift 2
      ;;
    --skills-dir)
      require_value "$@"
      SKILLS_DIR="$2"
      shift 2
      ;;
    --allow-insecure-http)
      ALLOW_INSECURE_HTTP=1
      shift
      ;;
    -h|--help)
      cat <<USAGE
Usage: install.sh [options]

Options:
  --base-url URL          Origin serving /downloads/* (default: https://izenberk.com)
  --mode MODE             skills-only | auto (default: skills-only)
  --skills-dir DIR        Target directory for global skills (default: ~/.gemini/config/skills)
                          Examples: ~/.claude/skills, ~/.codex/skills, <repo>/.agents/skills
  --allow-insecure-http   Allow plain http:// --base-url for local development/testing only

Note: To install the arlog v2.3.2 CLI binary itself, run:
  curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh
USAGE
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

BASE_URL="${BASE_URL%/}"

if [[ -z "${BASE_URL}" ]]; then
  echo "ERROR: --base-url (or BASE_URL) must not be empty" >&2
  exit 2
fi

if [[ "${ALLOW_INSECURE_HTTP}" == "1" ]]; then
  if [[ ! "${BASE_URL}" =~ ^https?://[A-Za-z0-9._:-]+$ ]]; then
    echo "ERROR: invalid BASE_URL format (expected http(s)://host[:port]): ${BASE_URL}" >&2
    exit 2
  fi
  CURL_PROTO="=http,https"
else
  if [[ "${BASE_URL}" =~ ^http:// ]]; then
    echo "ERROR: plain http:// is rejected by default; use https:// (or pass --allow-insecure-http for local dev): ${BASE_URL}" >&2
    exit 2
  fi
  if [[ ! "${BASE_URL}" =~ ^https://[A-Za-z0-9._:-]+$ ]]; then
    echo "ERROR: invalid BASE_URL format (expected https://host[:port]): ${BASE_URL}" >&2
    exit 2
  fi
  CURL_PROTO="=https"
fi

case "${MODE}" in
  skills-only|auto)
    TARGET_ARCHIVE="${SKILLS_ARCHIVE}"
    ;;
  full)
    echo "ERROR: --mode full is retired; arlog v2.3.2 binaries now install from GitHub Releases:" >&2
    echo "  curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh" >&2
    echo "Use --mode skills-only (default) to install the 6 Global Agent Skills." >&2
    exit 2
    ;;
  *)
    echo "ERROR: invalid --mode '${MODE}' (expected skills-only or auto)" >&2
    exit 2
    ;;
esac

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

echo "==> Fetching SHA256SUMS from ${BASE_URL}/downloads/SHA256SUMS"
curl -fsSL --proto "${CURL_PROTO}" --max-filesize "${MAX_SHA256SUMS_BYTES}"   "${BASE_URL}/downloads/SHA256SUMS" -o "${TMP_DIR}/SHA256SUMS"

EXPECTED_LINE="$(awk -v f="${TARGET_ARCHIVE}" '$2 == f && NF == 2 { print; exit }' "${TMP_DIR}/SHA256SUMS")"
if [[ -z "${EXPECTED_LINE}" ]]; then
  echo "ERROR: SHA256SUMS does not contain an entry for ${TARGET_ARCHIVE}" >&2
  exit 1
fi
printf '%s\n' "${EXPECTED_LINE}" > "${TMP_DIR}/expected.sha256"

echo "==> Downloading ${TARGET_ARCHIVE}"
curl -fsSL --proto "${CURL_PROTO}" --max-filesize "${MAX_ARCHIVE_BYTES}"   "${BASE_URL}/downloads/${TARGET_ARCHIVE}" -o "${TMP_DIR}/${TARGET_ARCHIVE}"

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

"${EXTRACT_ROOT}/install.sh" --skills-dir "${SKILLS_DIR}"
