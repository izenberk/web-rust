#!/usr/bin/env bash
# Pull-only VPS release updater for Mission Control (Spec 06 & Spec 19).
# Safe for unattended systemd timer polling:
#   - Exclusive non-blocking flock guard prevents overlapping runs
#   - Idempotent SHA-256 check skips binary download & restart when already up to date
#   - Automatic rollback (AUTO_ROLLBACK=1 default) + failed-SHA quarantine prevents crash-loops
#
# Usage:
#   GITHUB_REPO=owner/repo ./ops/scripts/deploy-pull.sh [vX.Y.Z | latest]
#
# Environment toggles:
#   FORCE_DEPLOY=1    Bypass idempotent SHA-256 skip & failed-release quarantine (default: 0)
#   AUTO_ROLLBACK=0   Disable automatic rollback on failed restart/healthcheck (default: 1)
#
# Exit codes:
#   0 = Deployed & /health verified, already up to date, quarantined skip, or lock held
#   1 = Invalid config/input or download/API failure (live binary untouched)
#   2 = SHA256 format or integrity mismatch (live binary untouched)
#   3 = Restart failed or /health failed all retries after swap (auto-rollback attempted if enabled)

set -euo pipefail
umask 077

readonly MAX_TAG_BYTES=64
readonly MAX_METADATA_BYTES=1048576
readonly MAX_BINARY_BYTES=104857600
readonly MAX_SHA256_BYTES=256
readonly MAX_TOKEN_BYTES=512
readonly MAX_HEALTH_BYTES=65536
readonly MAX_URL_BYTES=2048
readonly CURL_CONNECT_TIMEOUT_SEC=10
readonly CURL_MAX_TIME_SEC=120
readonly CURL_MAX_REDIRS=5
readonly HEALTH_RETRIES=3
readonly HEALTH_RETRY_DELAY_SEC="${HEALTH_RETRY_DELAY_SEC:-2}"
readonly HEALTH_TIMEOUT_SEC=5
readonly DEFAULT_APP_PORT=3000

APP_NAME="${APP_NAME:-mission-control}"
GITHUB_REPO="${GITHUB_REPO:-<GITHUB_OWNER>/<GITHUB_REPO>}"
OPT_DIR="${OPT_DIR:-/opt/${APP_NAME}}"
TOKEN_FILE="${TOKEN_FILE:-/etc/${APP_NAME}/gh-release.token}"
ENV_FILE="${ENV_FILE:-${OPT_DIR}/.env}"
GITHUB_API_BASE="${GITHUB_API_BASE:-https://api.github.com}"
HEALTH_HOST="${HEALTH_HOST:-127.0.0.1}"
SYSTEMCTL_BIN="${SYSTEMCTL_BIN:-/usr/bin/systemctl}"
USE_SUDO="${USE_SUDO:-1}"
ALLOW_INSECURE_HTTP="${ALLOW_INSECURE_HTTP:-0}"
FORCE_DEPLOY="${FORCE_DEPLOY:-0}"
AUTO_ROLLBACK="${AUTO_ROLLBACK:-1}"

TAG="${1:-latest}"
if [[ $# -gt 1 ]]; then
  echo "ERROR: expected at most 1 argument: [vX.Y.Z | latest]" >&2
  exit 1
fi

# 1. Validate all inputs, host/port config, toggles, and optional token BEFORE any network call or swap.
if [[ ! "${APP_NAME}" =~ ^[a-z0-9][a-z0-9_-]{0,31}$ ]]; then
  echo "ERROR: invalid APP_NAME '${APP_NAME}'" >&2
  exit 1
fi

if [[ "${FORCE_DEPLOY}" != "0" && "${FORCE_DEPLOY}" != "1" ]]; then
  echo "ERROR: FORCE_DEPLOY must be '0' or '1'" >&2
  exit 1
fi

if [[ "${AUTO_ROLLBACK}" != "0" && "${AUTO_ROLLBACK}" != "1" ]]; then
  echo "ERROR: AUTO_ROLLBACK must be '0' or '1'" >&2
  exit 1
fi

if [[ ! "${GITHUB_REPO}" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]; then
  echo "ERROR: invalid or unconfigured GITHUB_REPO '${GITHUB_REPO}'. Set GITHUB_REPO=owner/repo." >&2
  exit 1
fi
REPO_OWNER="${GITHUB_REPO%%/*}"
REPO_NAME="${GITHUB_REPO#*/}"
if [[ "${REPO_OWNER}" == "." || "${REPO_OWNER}" == ".." || "${REPO_NAME}" == "." || "${REPO_NAME}" == ".." ]]; then
  echo "ERROR: GITHUB_REPO segments must not be '.' or '..'" >&2
  exit 1
fi

if [[ ${#TAG} -gt ${MAX_TAG_BYTES} ]]; then
  echo "ERROR: release tag exceeds ${MAX_TAG_BYTES} bytes" >&2
  exit 1
fi
if [[ ! "${TAG}" =~ ^(latest|v[0-9]+\.[0-9]+\.[0-9]+([-.][A-Za-z0-9.]+)?)$ ]]; then
  echo "ERROR: invalid release tag '${TAG}' (expected 'latest' or 'vX.Y.Z')" >&2
  exit 1
fi

if [[ ! "${HEALTH_RETRY_DELAY_SEC}" =~ ^[0-9]{1,2}$ ]]; then
  echo "ERROR: invalid HEALTH_RETRY_DELAY_SEC '${HEALTH_RETRY_DELAY_SEC}'" >&2
  exit 1
fi

# Restrict HEALTH_HOST strictly to loopback to prevent URL/fragment injection and SSRF.
if [[ "${HEALTH_HOST}" != "127.0.0.1" && "${HEALTH_HOST}" != "localhost" && "${HEALTH_HOST}" != "[::1]" ]]; then
  echo "ERROR: HEALTH_HOST must be loopback ('127.0.0.1', 'localhost', or '[::1]')" >&2
  exit 1
fi

if [[ "${ALLOW_INSECURE_HTTP}" == "1" ]]; then
  if [[ ! "${GITHUB_API_BASE}" =~ ^https?://127\.0\.0\.1(:[0-9]{1,5})?$ ]]; then
    echo "ERROR: ALLOW_INSECURE_HTTP=1 is restricted to 127.0.0.1 mock endpoints" >&2
    exit 1
  fi
  CURL_PROTO="=http,https"
else
  if [[ ! "${GITHUB_API_BASE}" =~ ^https://[A-Za-z0-9._-]+(:[0-9]{1,5})?$ ]]; then
    echo "ERROR: GITHUB_API_BASE must use https://" >&2
    exit 1
  fi
  CURL_PROTO="=https"
fi

# Resolve target healthcheck port UP FRONT (matching server-control: BIND_ADDR > APP_PORT > default)
# without ever executing .env as shell code.
resolve_app_port() {
  if [[ -n "${APP_PORT:-}" ]]; then
    if [[ "${APP_PORT}" =~ ^[0-9]{1,5}$ ]] && (( APP_PORT >= 1 && APP_PORT <= 65535 )); then
      printf '%s\n' "${APP_PORT}"
      return 0
    fi
    echo "ERROR: invalid APP_PORT env override '${APP_PORT}'" >&2
    return 1
  fi

  if [[ -e "${ENV_FILE}" || -L "${ENV_FILE}" ]]; then
    if [[ ! -f "${ENV_FILE}" || ! -r "${ENV_FILE}" ]]; then
      echo "ERROR: ENV_FILE exists but is not a readable regular file: ${ENV_FILE}" >&2
      return 1
    fi
    python3 -c '
import re, sys

env_path, default_port = sys.argv[1], sys.argv[2]
try:
    raw_text = open(env_path, "r", encoding="utf-8").read()
except (OSError, UnicodeDecodeError) as exc:
    sys.stderr.write(f"ERROR: failed to read ENV_FILE as UTF-8: {exc}\n")
    sys.exit(1)

bind_port = None
app_port = None

def unquote_strict(val: str):
    if len(val) >= 2 and val[0] == val[-1] and val[0] in ("\"", "\x27"):
        return val[1:-1]
    if val and (val[0] in ("\"", "\x27") or val[-1] in ("\"", "\x27")):
        return None
    return val

for raw in raw_text.splitlines():
    line = raw.strip()
    if not line or line.startswith("#"):
        continue
    if "=" not in line:
        continue
    k, v = line.split("=", 1)
    k = k.strip()
    v = unquote_strict(v.strip())
    if k == "BIND_ADDR":
        if v is None:
            sys.stderr.write("ERROR: malformed quoted BIND_ADDR in .env\n")
            sys.exit(1)
        if v:
            m = re.match(r"^(?:\[[^\]]+\]|[^:]+):([0-9]{1,5})$", v)
            if not m or not (1 <= int(m.group(1)) <= 65535):
                sys.stderr.write(f"ERROR: invalid BIND_ADDR port in .env: {v}\n")
                sys.exit(1)
            bind_port = m.group(1)
    elif k == "APP_PORT":
        if v is None:
            sys.stderr.write("ERROR: malformed quoted APP_PORT in .env\n")
            sys.exit(1)
        if v:
            if not re.match(r"^[0-9]{1,5}$", v) or not (1 <= int(v) <= 65535):
                sys.stderr.write(f"ERROR: invalid APP_PORT in .env: {v}\n")
                sys.exit(1)
            app_port = v

if bind_port is not None:
    print(bind_port)
elif app_port is not None:
    print(app_port)
else:
    sys.stderr.write(f"WARN: neither BIND_ADDR nor APP_PORT found in {env_path}; defaulting to {default_port}\n")
    print(default_port)
' "${ENV_FILE}" "${DEFAULT_APP_PORT}"
    return $?
  fi

  printf '%s\n' "${DEFAULT_APP_PORT}"
}

PORT="$(resolve_app_port)"

# Optional private-repo GitHub PAT: fail closed on broken symlink, non-regular file,
# group/world-readable permissions, multi-line content, oversize, or invalid chars.
AUTH_TOKEN=""
if [[ -e "${TOKEN_FILE}" || -L "${TOKEN_FILE}" ]]; then
  if [[ ! -f "${TOKEN_FILE}" || ! -r "${TOKEN_FILE}" ]]; then
    echo "ERROR: token path exists but is not a readable regular file: ${TOKEN_FILE}" >&2
    exit 1
  fi
  AUTH_TOKEN="$(python3 -c '
import os, re, stat, sys

path, limit = sys.argv[1], int(sys.argv[2])
st = os.stat(path)
if st.st_mode & 0o077:
    sys.stderr.write(f"ERROR: token file {path} must not be group/world accessible (expected chmod 600)\n")
    sys.exit(1)
if st.st_size == 0 or st.st_size > limit:
    sys.stderr.write(f"ERROR: token file size ({st.st_size} B) outside 1..={limit} B\n")
    sys.exit(1)
try:
    raw = open(path, "rb").read(limit + 1).decode("ascii")
except UnicodeDecodeError:
    sys.stderr.write("ERROR: token file contains non-ASCII bytes\n")
    sys.exit(1)
# Allow at most one trailing LF or CRLF; reject multi-line files.
if raw.endswith("\r\n"):
    token = raw[:-2]
elif raw.endswith("\n"):
    token = raw[:-1]
else:
    token = raw
if "\n" in token or "\r" in token or not re.match(r"^[A-Za-z0-9_.-]+$", token):
    sys.stderr.write("ERROR: token file must contain a single-line token with valid characters\n")
    sys.exit(1)
print(token)
' "${TOKEN_FILE}" "${MAX_TOKEN_BYTES}")"
fi

readonly BIN_ASSET="${APP_NAME}-linux-x86_64"
readonly SHA_ASSET="${APP_NAME}-linux-x86_64.sha256"
readonly LOCK_FILE="${OPT_DIR}/deploy.lock"
readonly FAILED_SHA_FILE="${OPT_DIR}/.failed-release.sha256"

mkdir -p "${OPT_DIR}/tmp"

# 2. Acquire exclusive non-blocking lock so overlapping systemd timer ticks never race.
if command -v flock >/dev/null 2>&1; then
  exec 9>"${LOCK_FILE}"
  if ! flock -n 9; then
    echo "==> Another deploy-pull.sh process holds ${LOCK_FILE}; skipping overlapping run."
    exit 0
  fi
fi

WORK_DIR="$(mktemp -d "${OPT_DIR}/tmp/release.XXXXXX")"

cleanup() {
  rm -rf "${WORK_DIR}"
}
trap cleanup EXIT

# Bounded HTTP GET using curl -q -K - stdin (ignores ~/.curlrc, keeps tokens out of argv,
# strips Authorization on cross-host redirects, and hard-caps chunked & sized streams).
curl_fetch_bounded() {
  local url="$1"
  local out_file="$2"
  local max_bytes="$3"
  local accept_hdr="$4"

  if [[ ${#url} -gt ${MAX_URL_BYTES} ]]; then
    echo "ERROR: download URL exceeds ${MAX_URL_BYTES} bytes" >&2
    return 1
  fi

  local curl_cfg
  curl_cfg=$(printf 'header = "Accept: %s"\nheader = "User-Agent: %s-deploy-pull"\nheader = "X-GitHub-Api-Version: 2022-11-28"\n' "${accept_hdr}" "${APP_NAME}")
  if [[ -n "${AUTH_TOKEN}" ]]; then
    curl_cfg=$(printf '%s\nheader = "Authorization: Bearer %s"\n' "${curl_cfg}" "${AUTH_TOKEN}")
  fi

  # Deliberately omit --location-trusted so curl strips Authorization on cross-host redirects (S3).
  if ! printf '%s\n' "${curl_cfg}" | curl -q -fsSL \
      --globoff \
      --proto "${CURL_PROTO}" \
      --proto-redir "${CURL_PROTO}" \
      --max-redirs "${CURL_MAX_REDIRS}" \
      --connect-timeout "${CURL_CONNECT_TIMEOUT_SEC}" \
      --max-time "${CURL_MAX_TIME_SEC}" \
      --max-filesize "${max_bytes}" \
      -K - \
      -- "${url}" | python3 -c '
import sys
out_path, limit = sys.argv[1], int(sys.argv[2])
total = 0
with open(out_path, "wb") as f:
    while True:
        chunk = sys.stdin.buffer.read(65536)
        if not chunk:
            break
        total += len(chunk)
        if total > limit:
            sys.stderr.write(f"ERROR: response exceeded hard cap of {limit} bytes\n")
            sys.exit(1)
        f.write(chunk)
' "${out_file}" "${max_bytes}"; then
    rm -f "${out_file}"
    return 1
  fi
}

if [[ "${TAG}" == "latest" ]]; then
  RELEASE_API_URL="${GITHUB_API_BASE}/repos/${GITHUB_REPO}/releases/latest"
else
  RELEASE_API_URL="${GITHUB_API_BASE}/repos/${GITHUB_REPO}/releases/tags/${TAG}"
fi

echo "==> Querying release metadata (${GITHUB_REPO} @ ${TAG})"
METADATA_FILE="${WORK_DIR}/release.json"
if ! curl_fetch_bounded "${RELEASE_API_URL}" "${METADATA_FILE}" "${MAX_METADATA_BYTES}" "application/vnd.github+json"; then
  echo "ERROR: failed to fetch release metadata from ${RELEASE_API_URL}" >&2
  exit 1
fi

# Extract and strictly pin asset API URLs to the exact origin + path prefix of GITHUB_API_BASE
# so AUTH_TOKEN can never be sent to an untrusted host or '@' userinfo SSRF target.
ASSET_URLS="$(python3 -c '
import json, sys
from urllib.parse import urlsplit

meta_path, bin_name, sha_name, api_base, repo = sys.argv[1:6]
base_parts = urlsplit(api_base)
base_port = base_parts.port or (443 if base_parts.scheme == "https" else 80)
expected_prefix = f"/repos/{repo}/releases/assets/"

try:
    with open(meta_path, "r", encoding="utf-8") as f:
        doc = json.load(f)
except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
    sys.stderr.write(f"ERROR: malformed release metadata JSON: {exc}\n")
    sys.exit(1)

if not isinstance(doc, dict) or not isinstance(doc.get("assets"), list):
    sys.stderr.write("ERROR: release metadata must be a JSON object with an assets list\n")
    sys.exit(1)

found = {}
for item in doc["assets"]:
    if not isinstance(item, dict):
        continue
    name = item.get("name")
    url = item.get("url")
    if name not in (bin_name, sha_name):
        continue
    if name in found:
        sys.stderr.write(f"ERROR: duplicate asset entry in release metadata: {name}\n")
        sys.exit(1)
    if not isinstance(url, str) or not url:
        sys.stderr.write(f"ERROR: missing asset URL for {name}\n")
        sys.exit(1)
    if any(ord(c) < 0x21 or ord(c) > 0x7e for c in url):
        sys.stderr.write(f"ERROR: asset URL for {name} contains invalid characters\n")
        sys.exit(1)
    parts = urlsplit(url)
    if parts.username is not None or parts.password is not None:
        sys.stderr.write(f"ERROR: asset URL for {name} must not contain userinfo\n")
        sys.exit(1)
    url_port = parts.port or (443 if parts.scheme == "https" else 80)
    if (parts.scheme, parts.hostname, url_port) != (base_parts.scheme, base_parts.hostname, base_port):
        sys.stderr.write(f"ERROR: asset URL origin mismatch for {name} (refusing cross-origin auth request)\n")
        sys.exit(1)
    if not parts.path.startswith(expected_prefix):
        sys.stderr.write(f"ERROR: asset URL path outside {expected_prefix} for {name}\n")
        sys.exit(1)
    found[name] = url

if bin_name not in found or sha_name not in found:
    sys.stderr.write(f"ERROR: release missing required assets ({bin_name}, {sha_name})\n")
    sys.exit(1)

print(found[bin_name])
print(found[sha_name])
' "${METADATA_FILE}" "${BIN_ASSET}" "${SHA_ASSET}" "${GITHUB_API_BASE}" "${GITHUB_REPO}")"

BIN_URL="$(printf '%s\n' "${ASSET_URLS}" | sed -n '1p')"
SHA_URL="$(printf '%s\n' "${ASSET_URLS}" | sed -n '2p')"

echo "==> Downloading ${SHA_ASSET}"
if ! curl_fetch_bounded "${SHA_URL}" "${WORK_DIR}/${SHA_ASSET}" "${MAX_SHA256_BYTES}" "application/octet-stream"; then
  echo "ERROR: failed to download ${SHA_ASSET}" >&2
  exit 1
fi

# Validate .sha256 strictly (no CRLF, no blank/multi lines, exact basename) BEFORE downloading binary.
if ! python3 -c '
import re, sys

sha_path, expected_name = sys.argv[1], sys.argv[2]
try:
    raw = open(sha_path, "rb").read().decode("ascii")
except (OSError, UnicodeDecodeError):
    sys.stderr.write("ERROR: sha256 file contains non-ASCII bytes\n")
    sys.exit(1)
if "\r" in raw:
    sys.stderr.write("ERROR: sha256 file must use LF line endings (CRLF rejected)\n")
    sys.exit(1)
lines = raw.split("\n")
if lines and lines[-1] == "":
    lines.pop()
if len(lines) != 1:
    sys.stderr.write("ERROR: sha256 file must contain strictly one line\n")
    sys.exit(1)
pat = re.compile(r"^[0-9a-fA-F]{64} [ *]" + re.escape(expected_name) + r"$")
if not pat.match(lines[0]):
    sys.stderr.write("ERROR: sha256 file format or target filename mismatch\n")
    sys.exit(1)
' "${WORK_DIR}/${SHA_ASSET}" "${BIN_ASSET}"; then
  exit 2
fi

REMOTE_SHA="$(awk '{print tolower($1)}' "${WORK_DIR}/${SHA_ASSET}")"

# 3. Unattended safety: skip quarantined broken releases & skip identical live binaries BEFORE downloading binary.
if [[ "${FORCE_DEPLOY}" != "1" ]]; then
  if [[ -f "${FAILED_SHA_FILE}" && -r "${FAILED_SHA_FILE}" ]]; then
    FAILED_SHA="$(awk 'NR==1 {print tolower($1); exit}' "${FAILED_SHA_FILE}")"
    if [[ -n "${FAILED_SHA}" && "${FAILED_SHA}" == "${REMOTE_SHA}" ]]; then
      echo "WARN: skipping quarantined release sha256=${REMOTE_SHA} (previously failed deploy/healthcheck); publish a newer release or re-run with FORCE_DEPLOY=1" >&2
      exit 0
    fi
  fi

  if [[ -f "${OPT_DIR}/app" && -r "${OPT_DIR}/app" ]]; then
    CURRENT_SHA="$(sha256sum "${OPT_DIR}/app" | awk '{print tolower($1)}')"
    if [[ "${CURRENT_SHA}" == "${REMOTE_SHA}" ]]; then
      echo "==> Already up to date (sha256=${REMOTE_SHA}); skipping binary download and service restart."
      exit 0
    fi
  fi
fi

echo "==> Downloading ${BIN_ASSET}"
if ! curl_fetch_bounded "${BIN_URL}" "${WORK_DIR}/${BIN_ASSET}" "${MAX_BINARY_BYTES}" "application/octet-stream"; then
  echo "ERROR: failed to download ${BIN_ASSET}" >&2
  exit 1
fi

echo "==> Verifying SHA256 integrity"
if ! (cd "${WORK_DIR}" && sha256sum -c --strict "${SHA_ASSET}"); then
  echo "ERROR: SHA256 checksum mismatch; aborting without modifying ${OPT_DIR}/app" >&2
  exit 2
fi

HEALTH_URL="http://${HEALTH_HOST}:${PORT}/health"

restart_service() {
  if [[ "${USE_SUDO}" == "1" ]]; then
    sudo -n "${SYSTEMCTL_BIN}" restart "${APP_NAME}" 9>&-
  else
    "${SYSTEMCTL_BIN}" restart "${APP_NAME}" 9>&-
  fi
}

check_health() {
  local label="$1"
  local attempt
  echo "==> Running ${label} healthcheck (${HEALTH_URL}, ${HEALTH_RETRIES} attempts)"
  for attempt in $(seq 1 "${HEALTH_RETRIES}"); do
    if curl -q -fsS \
        --globoff \
        --proto "=http" \
        --max-redirs 0 \
        --connect-timeout "${HEALTH_TIMEOUT_SEC}" \
        --max-time "${HEALTH_TIMEOUT_SEC}" \
        --max-filesize "${MAX_HEALTH_BYTES}" \
        -- "${HEALTH_URL}" 2>/dev/null | python3 -c '
import json, sys
limit = int(sys.argv[1])
data = sys.stdin.buffer.read(limit + 1)
if len(data) > limit:
    sys.exit(1)
try:
    doc = json.loads(data.decode("utf-8"))
except (UnicodeDecodeError, json.JSONDecodeError):
    sys.exit(1)
sys.exit(0 if isinstance(doc, dict) and doc.get("status") == "ok" else 1)
' "${MAX_HEALTH_BYTES}"; then
      echo "==> ${label} healthcheck succeeded on attempt ${attempt}/${HEALTH_RETRIES}"
      return 0
    fi
    echo "WARN: ${label} healthcheck attempt ${attempt}/${HEALTH_RETRIES} failed" >&2
    if [[ "${attempt}" -lt "${HEALTH_RETRIES}" ]]; then
      sleep "${HEALTH_RETRY_DELAY_SEC}"
    fi
  done
  return 1
}

print_rollback_guidance() {
  if [[ -f "${OPT_DIR}/app.prev" ]]; then
    echo "ROLLBACK COMMAND:" >&2
    echo "  mv -f ${OPT_DIR}/app.prev ${OPT_DIR}/app && sudo ${SYSTEMCTL_BIN} restart ${APP_NAME}" >&2
  else
    echo "NOTE: no previous ${OPT_DIR}/app.prev backup existed (initial install)." >&2
  fi
}

record_failed_sha() {
  printf '%s\n' "${REMOTE_SHA}" > "${WORK_DIR}/failed.sha256"
  chmod 0600 "${WORK_DIR}/failed.sha256"
  mv -f "${WORK_DIR}/failed.sha256" "${FAILED_SHA_FILE}"
}

handle_deploy_failure() {
  local reason="$1"
  echo "ERROR: ${reason}" >&2
  record_failed_sha

  if [[ "${AUTO_ROLLBACK}" == "1" && -f "${OPT_DIR}/app.prev" ]]; then
    echo "==> AUTO_ROLLBACK=1: restoring ${OPT_DIR}/app.prev -> ${OPT_DIR}/app (quarantined sha256=${REMOTE_SHA})" >&2
    mv -f "${OPT_DIR}/app.prev" "${OPT_DIR}/app"
    if restart_service; then
      if check_health "auto-rollback"; then
        echo "==> AUTO-ROLLBACK SUCCEEDED: previous binary restored and healthy." >&2
        exit 3
      fi
      echo "ERROR: AUTO-ROLLBACK restarted ${APP_NAME} but healthcheck still failed." >&2
    else
      echo "ERROR: AUTO-ROLLBACK failed to restart ${APP_NAME}." >&2
    fi
    exit 3
  fi

  print_rollback_guidance
  exit 3
}

# Atomic rollback backup (staged inside WORK_DIR so EXIT trap cleans up on ENOSPC) + atomic binary swap.
if [[ -f "${OPT_DIR}/app" ]]; then
  echo "==> Backing up current binary to ${OPT_DIR}/app.prev"
  cp -pf "${OPT_DIR}/app" "${WORK_DIR}/app.prev.staging"
  mv -f "${WORK_DIR}/app.prev.staging" "${OPT_DIR}/app.prev"
fi

echo "==> Installing verified binary atomically to ${OPT_DIR}/app"
chmod 0755 "${WORK_DIR}/${BIN_ASSET}"
mv -f "${WORK_DIR}/${BIN_ASSET}" "${OPT_DIR}/app"

echo "==> Restarting systemd service (${APP_NAME})"
if ! restart_service; then
  handle_deploy_failure "failed to restart ${APP_NAME} via ${SYSTEMCTL_BIN}"
fi

if check_health "post-deploy"; then
  rm -f "${FAILED_SHA_FILE}"
  echo "==> Deploy succeeded (sha256=${REMOTE_SHA}): ${HEALTH_URL} returned healthy status"
  exit 0
fi

handle_deploy_failure "healthcheck failed after ${HEALTH_RETRIES} attempts against ${HEALTH_URL}"
