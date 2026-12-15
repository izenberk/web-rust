#!/usr/bin/env bash
# Deterministic packager and verifier for the izenberk.com Global Agent Skills bundle
# (v2.3.2: 5 Sequential Workflow Phases + 1 Cross-Cutting arlog-ops v2.3 skill).
#
# Usage:
#   bash scripts/package-arlog-bundle.sh --build [--skills-dir PATH]
#   bash scripts/package-arlog-bundle.sh --verify

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${REPO_ROOT}/web-ui/public/downloads"
SSR_SKILLS_DIR="${REPO_ROOT}/crates/web-ssr/assets/skills"

BUNDLE_VERSION="2.3.2"
ARLOG_VERSION="2.3.2"
SKILLS_ARCHIVE="agent-skills-v${BUNDLE_VERSION}.tar.gz"
INSTALLER_NAME="install.sh"
CHECKSUM_FILE="SHA256SUMS"
MANIFEST_FILE="manifest.json"

MAX_TOTAL_BYTES=1048576
MAX_SINGLE_ARCHIVE_BYTES=3145728
MAX_MANIFEST_BYTES=65536
MAX_SHA256SUMS_BYTES=8192

REQUIRED_SKILLS=(
  "req-analyzer"
  "jit-spec"
  "spec-implement"
  "redteam-review"
  "session-handoff"
  "arlog-ops"
)

MODE=""
SKILLS_DIR="${SKILLS_DIR:-/home/izenberk/.gemini/config/skills}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --build)
      MODE="build"
      shift
      ;;
    --verify)
      MODE="verify"
      shift
      ;;
    --skills-dir)
      if [[ $# -lt 2 || -z "$2" ]]; then
        echo "ERROR: --skills-dir requires a value" >&2
        exit 2
      fi
      SKILLS_DIR="$2"
      shift 2
      ;;
    -h|--help)
      echo "Usage: $0 (--build [--skills-dir PATH] | --verify)"
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if [[ -z "${MODE}" ]]; then
  echo "ERROR: specify --build or --verify" >&2
  exit 2
fi

write_inner_install_script() {
  local dest="$1"
  cat > "${dest}" <<EOF
#!/usr/bin/env bash
# Offline/extracted Bash installer for Global Agent Skills v${BUNDLE_VERSION}
# (5 Sequential Phases + 1 Cross-Cutting arlog-ops v2.3 skill).
set -euo pipefail

SCRIPT_DIR="\$(cd "\$(dirname "\${BASH_SOURCE[0]}")" && pwd)"
SKILLS_DIR="\${SKILLS_DIR:-\${HOME}/.gemini/config/skills}"

require_arg() {
  if [[ \$# -lt 2 || -z "\$2" ]]; then
    echo "ERROR: \$1 requires a value" >&2
    exit 2
  fi
}

while [[ \$# -gt 0 ]]; do
  case "\$1" in
    --skills-dir)
      require_arg "\$@"
      SKILLS_DIR="\$2"
      shift 2
      ;;
    --skills-only)
      shift
      ;;
    -h|--help)
      cat <<USAGE
Usage: ./install.sh [--skills-dir DIR]

Options:
  --skills-dir DIR   Target directory for global skills (default: ~/.gemini/config/skills)
                     Examples: ~/.claude/skills, ~/.codex/skills, <repo>/.agents/skills
USAGE
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: \$1" >&2
      exit 2
      ;;
  esac
done

if [[ ! -d "\${SCRIPT_DIR}/skills" ]]; then
  echo "ERROR: extracted archive missing skills/ directory" >&2
  exit 1
fi

mkdir -p "\${SKILLS_DIR}"
installed=0
for skill_path in "\${SCRIPT_DIR}/skills"/*; do
  [[ -d "\${skill_path}" ]] || continue
  skill_name="\$(basename "\${skill_path}")"
  rm -rf "\${SKILLS_DIR}/\${skill_name}"
  cp -R "\${skill_path}" "\${SKILLS_DIR}/\${skill_name}"
  echo "Installed global skill -> \${SKILLS_DIR}/\${skill_name}"
  installed=\$((installed + 1))
done

echo ""
echo "Done: installed \${installed} Global Agent Skills (5 Sequential Phases + arlog-ops v2.3) into \${SKILLS_DIR}"
echo "Note: If you have the arlog CLI installed, re-sync arlog-ops to match your binary version anytime with:"
echo "  arlog skill install --gemini --force   # or --claude | --codex | --project | --dir \"\${SKILLS_DIR}\""
EOF
  chmod 0755 "${dest}"
}

write_bundle_readme() {
  local dest="$1"
  cat > "${dest}" <<EOF
# Global Agent Skills Bundle v${BUNDLE_VERSION}

Packaged from [izenberk.com/tools/agent-skills](https://izenberk.com/tools/agent-skills) for Linux, macOS, and WSL.

## Contents (5 Sequential Phases + 1 Cross-Cutting Skill)
- \`skills/\`:
  - **Phase 1 · \`req-analyzer\`** — Interrogates vague requirements into a frozen Requirements Brief
  - **Phase 2 · \`jit-spec\`** — Converts a settled brief into a falsifiable technical spec with compile-time bounds
  - **Phase 3 · \`spec-implement\`** — Implements an agent-delegated slice strictly from a LOCKED spec + quality gates
  - **Phase 4 · \`redteam-review\`** — Adversarially audits code and diffs against locked specs & failure invariants
  - **Phase 5 · \`session-handoff\`** — Compresses settled state, verified proofs, and dead-ends into a compact handoff
  - **Cross-Cutting · \`arlog-ops\`** — MCP-first operational guide for \`arlog\` v2.3 (\`SKILL.md\` + \`references/cli.md\`)
- \`install.sh\`: Offline Bash installer for this extracted archive

## Quick Install (Bash: Linux / macOS / WSL)
\`\`\`bash
./install.sh
# Or choose another agent skills directory:
./install.sh --skills-dir "\$HOME/.claude/skills"
./install.sh --skills-dir "\$HOME/.codex/skills"
./install.sh --skills-dir "<repo>/.agents/skills"
\`\`\`

## Keeping \`arlog-ops\` Synced With Your \`arlog\` Binary
If you have \`arlog\` installed (pre-built binary or Cargo), you can re-sync \`arlog-ops\` to match your exact binary version anytime:
\`\`\`bash
arlog skill install --gemini --force   # or --claude | --codex | --project
\`\`\`
EOF
}

write_standalone_installer() {
  local dest="$1"
  cat > "${dest}" <<EOF
#!/usr/bin/env bash
# Verified remote Bash installer for Global Agent Skills v${BUNDLE_VERSION}
# (5 Sequential Phases + 1 Cross-Cutting arlog-ops v2.3 skill).
# Enforces HTTPS by default and verifies SHA-256 against SHA256SUMS before unpacking.
set -euo pipefail

BASE_URL="\${BASE_URL:-https://izenberk.com}"
MODE="\${MODE:-skills-only}"
SKILLS_DIR="\${SKILLS_DIR:-\${HOME}/.gemini/config/skills}"
ALLOW_INSECURE_HTTP=0

SKILLS_ARCHIVE="${SKILLS_ARCHIVE}"
MAX_SHA256SUMS_BYTES=${MAX_SHA256SUMS_BYTES}
MAX_ARCHIVE_BYTES=${MAX_SINGLE_ARCHIVE_BYTES}

require_value() {
  if [[ \$# -lt 2 || -z "\$2" ]]; then
    echo "ERROR: \$1 requires a value" >&2
    exit 2
  fi
}

while [[ \$# -gt 0 ]]; do
  case "\$1" in
    --base-url)
      require_value "\$@"
      BASE_URL="\$2"
      shift 2
      ;;
    --mode)
      require_value "\$@"
      MODE="\$2"
      shift 2
      ;;
    --skills-dir)
      require_value "\$@"
      SKILLS_DIR="\$2"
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

Note: To install the arlog v${ARLOG_VERSION} CLI binary itself, run:
  curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh
USAGE
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: \$1" >&2
      exit 2
      ;;
  esac
done

BASE_URL="\${BASE_URL%/}"

if [[ -z "\${BASE_URL}" ]]; then
  echo "ERROR: --base-url (or BASE_URL) must not be empty" >&2
  exit 2
fi

if [[ "\${ALLOW_INSECURE_HTTP}" == "1" ]]; then
  if [[ ! "\${BASE_URL}" =~ ^https?://[A-Za-z0-9._:-]+$ ]]; then
    echo "ERROR: invalid BASE_URL format (expected http(s)://host[:port]): \${BASE_URL}" >&2
    exit 2
  fi
  CURL_PROTO="=http,https"
else
  if [[ "\${BASE_URL}" =~ ^http:// ]]; then
    echo "ERROR: plain http:// is rejected by default; use https:// (or pass --allow-insecure-http for local dev): \${BASE_URL}" >&2
    exit 2
  fi
  if [[ ! "\${BASE_URL}" =~ ^https://[A-Za-z0-9._:-]+$ ]]; then
    echo "ERROR: invalid BASE_URL format (expected https://host[:port]): \${BASE_URL}" >&2
    exit 2
  fi
  CURL_PROTO="=https"
fi

case "\${MODE}" in
  skills-only|auto)
    TARGET_ARCHIVE="\${SKILLS_ARCHIVE}"
    ;;
  full)
    echo "ERROR: --mode full is retired; arlog v${ARLOG_VERSION} binaries now install from GitHub Releases:" >&2
    echo "  curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh" >&2
    echo "Use --mode skills-only (default) to install the 6 Global Agent Skills." >&2
    exit 2
    ;;
  *)
    echo "ERROR: invalid --mode '\${MODE}' (expected skills-only or auto)" >&2
    exit 2
    ;;
esac

TMP_DIR="\$(mktemp -d)"
cleanup() {
  rm -rf "\${TMP_DIR}"
}
trap cleanup EXIT

echo "==> Fetching SHA256SUMS from \${BASE_URL}/downloads/SHA256SUMS"
curl -fsSL --proto "\${CURL_PROTO}" --max-filesize "\${MAX_SHA256SUMS_BYTES}" \
  "\${BASE_URL}/downloads/SHA256SUMS" -o "\${TMP_DIR}/SHA256SUMS"

EXPECTED_LINE="\$(awk -v f="\${TARGET_ARCHIVE}" '\$2 == f && NF == 2 { print; exit }' "\${TMP_DIR}/SHA256SUMS")"
if [[ -z "\${EXPECTED_LINE}" ]]; then
  echo "ERROR: SHA256SUMS does not contain an entry for \${TARGET_ARCHIVE}" >&2
  exit 1
fi
printf '%s\n' "\${EXPECTED_LINE}" > "\${TMP_DIR}/expected.sha256"

echo "==> Downloading \${TARGET_ARCHIVE}"
curl -fsSL --proto "\${CURL_PROTO}" --max-filesize "\${MAX_ARCHIVE_BYTES}" \
  "\${BASE_URL}/downloads/\${TARGET_ARCHIVE}" -o "\${TMP_DIR}/\${TARGET_ARCHIVE}"

echo "==> Verifying SHA-256 integrity"
(
  cd "\${TMP_DIR}"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c --strict expected.sha256
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -c expected.sha256
  else
    echo "ERROR: neither sha256sum nor shasum found" >&2
    exit 1
  fi
)

mkdir -p "\${TMP_DIR}/unpack"
tar -xzf "\${TMP_DIR}/\${TARGET_ARCHIVE}" -C "\${TMP_DIR}/unpack"

EXTRACT_ROOT="\$(find "\${TMP_DIR}/unpack" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
if [[ -z "\${EXTRACT_ROOT}" || ! -x "\${EXTRACT_ROOT}/install.sh" ]]; then
  echo "ERROR: extracted archive missing executable install.sh" >&2
  exit 1
fi

"\${EXTRACT_ROOT}/install.sh" --skills-dir "\${SKILLS_DIR}"
EOF
  chmod 0755 "${dest}"
}

copy_clean_skills() {
  local dest_skills_dir="$1"
  mkdir -p "${dest_skills_dir}"
  for skill in "${REQUIRED_SKILLS[@]}"; do
    local src="${SKILLS_DIR}/${skill}"
    if [[ ! -f "${src}/SKILL.md" ]]; then
      echo "ERROR: missing required global skill: ${src}/SKILL.md" >&2
      exit 1
    fi
    if [[ "${skill}" == "arlog-ops" && ! -f "${src}/references/cli.md" ]]; then
      echo "ERROR: missing required arlog-ops CLI reference: ${src}/references/cli.md" >&2
      exit 1
    fi
    mkdir -p "${dest_skills_dir}/${skill}"
    # Copy regular files excluding NTFS Zone.Identifier streams and dotfiles.
    (
      cd "${src}"
      while IFS= read -r -d '' rel_file; do
        local clean_rel="${rel_file#./}"
        [[ "${clean_rel}" == *":Zone.Identifier" ]] && continue
        [[ "$(basename "${clean_rel}")" == .* ]] && continue
        mkdir -p "${dest_skills_dir}/${skill}/$(dirname "${clean_rel}")"
        cp -p "${clean_rel}" "${dest_skills_dir}/${skill}/${clean_rel}"
      done < <(find . -type f -print0 | sort -z)
    )
  done
}

sync_ssr_skill_previews() {
  local staged_skills_dir="$1"
  rm -rf "${SSR_SKILLS_DIR}"
  mkdir -p "${SSR_SKILLS_DIR}"
  for skill in "${REQUIRED_SKILLS[@]}"; do
    mkdir -p "${SSR_SKILLS_DIR}/${skill}"
    cp "${staged_skills_dir}/${skill}/SKILL.md" "${SSR_SKILLS_DIR}/${skill}/SKILL.md"
  done
}

build_bundle() {
  local tmp_stage
  tmp_stage="$(mktemp -d)"
  # shellcheck disable=SC2064
  trap "rm -rf '${tmp_stage}'" EXIT

  mkdir -p "${OUT_DIR}"
  rm -f "${OUT_DIR}"/arlog-v*-linux-x86_64-bundle.tar.gz "${OUT_DIR}"/agent-skills-v*.tar.gz

  # 1. Stage Portable 6-Skill archive (5 Sequential Phases + 1 Cross-Cutting arlog-ops v2.3)
  local skills_stage="${tmp_stage}/agent-skills-v${BUNDLE_VERSION}"
  mkdir -p "${skills_stage}"
  copy_clean_skills "${skills_stage}/skills"
  write_inner_install_script "${skills_stage}/install.sh"
  write_bundle_readme "${skills_stage}/README.md"

  # Keep compile-time SSR SKILL.md previews in exact parity with the packaged archive
  sync_ssr_skill_previews "${skills_stage}/skills"

  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='UTC 2026-12-15 00:00:00' \
    -C "${tmp_stage}" -cf - "agent-skills-v${BUNDLE_VERSION}" \
    | gzip -9 -n > "${OUT_DIR}/${SKILLS_ARCHIVE}"

  # 2. Standalone hardened remote Bash installer
  write_standalone_installer "${OUT_DIR}/${INSTALLER_NAME}"

  # 3. SHA256SUMS
  (
    cd "${OUT_DIR}"
    sha256sum "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" > "${CHECKSUM_FILE}"
  )

  # 4. Machine-readable manifest.json
  python3 - "${OUT_DIR}" "${BUNDLE_VERSION}" "${ARLOG_VERSION}" "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" "${skills_stage}/skills" <<'PY'
import hashlib, json, os, sys
from datetime import datetime, timezone

out_dir, bundle_ver, arlog_ver, skills_arc, installer, skills_root = sys.argv[1:7]

def file_meta(name):
    p = os.path.join(out_dir, name)
    data = open(p, "rb").read()
    return len(data), hashlib.sha256(data).hexdigest()

skills_sz, skills_sha = file_meta(skills_arc)
inst_sz, inst_sha = file_meta(installer)

skill_stages = [
    ("req-analyzer", "Phase 1 · Requirements Brief"),
    ("jit-spec", "Phase 2 · Technical Spec"),
    ("spec-implement", "Phase 3 · Fail-Closed Implement"),
    ("redteam-review", "Phase 4 · Adversarial Audit"),
    ("session-handoff", "Phase 5 · Context Handoff"),
    ("arlog-ops", "Cross-Cutting · arlog v2.3 Ledger Ops"),
]

skills_list = []
for name, stage in skill_stages:
    sdir = os.path.join(skills_root, name)
    count = 0
    for _r, _d, files in os.walk(sdir):
        count += len(files)
    skills_list.append({"name": name, "stage": stage, "files": count})

manifest = {
    "schema_version": 1,
    "bundle_version": bundle_ver,
    "arlog_version": arlog_ver,
    "generated_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "artifacts": [
        {
            "id": "agent-skills-portable",
            "filename": skills_arc,
            "url": f"/downloads/{skills_arc}",
            "platform": "any OS (Linux / macOS / WSL)",
            "kind": "skills_only",
            "size_bytes": skills_sz,
            "sha256": skills_sha,
        },
        {
            "id": "agent-skills-installer-sh",
            "filename": installer,
            "url": f"/downloads/{installer}",
            "platform": "Bash (Linux / macOS / WSL) + curl + sha256sum",
            "kind": "installer",
            "size_bytes": inst_sz,
            "sha256": inst_sha,
        },
    ],
    "skills": skills_list,
}

with open(os.path.join(out_dir, "manifest.json"), "w", encoding="utf-8") as f:
    json.dump(manifest, f, indent=2)
    f.write("\n")
PY

  rm -rf "${tmp_stage}"
  trap - EXIT
  echo "==> Built Global Agent Skills v${BUNDLE_VERSION} artifacts in ${OUT_DIR}"
  verify_bundle
}

verify_bundle() {
  echo "==> Verifying Global Agent Skills v${BUNDLE_VERSION} bundle integrity in ${OUT_DIR}"
  bash -n "${BASH_SOURCE[0]}"
  bash -n "${OUT_DIR}/${INSTALLER_NAME}"

  for req in "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" "${CHECKSUM_FILE}" "${MANIFEST_FILE}"; do
    if [[ ! -f "${OUT_DIR}/${req}" ]]; then
      echo "ERROR: missing required bundle file: ${OUT_DIR}/${req}" >&2
      exit 1
    fi
  done

  # 1. Verify SHA256SUMS strictly
  (
    cd "${OUT_DIR}"
    sha256sum -c --strict "${CHECKSUM_FILE}"
  )

  # 2. Verify caps, manifest parity, archive hygiene, and SSR preview parity
  python3 - "${OUT_DIR}" "${SSR_SKILLS_DIR}" "${MAX_TOTAL_BYTES}" "${MAX_SINGLE_ARCHIVE_BYTES}" "${MAX_MANIFEST_BYTES}" "${MAX_SHA256SUMS_BYTES}" "${SKILLS_ARCHIVE}" "${BUNDLE_VERSION}" "${ARLOG_VERSION}" <<'PY'
import hashlib, json, os, re, sys, tarfile

out_dir = sys.argv[1]
ssr_skills_dir = sys.argv[2]
max_total = int(sys.argv[3])
max_single = int(sys.argv[4])
max_manifest = int(sys.argv[5])
max_sums = int(sys.argv[6])
skills_arc = sys.argv[7]
bundle_ver = sys.argv[8]
arlog_ver = sys.argv[9]

expected_files = {skills_arc, "install.sh", "SHA256SUMS", "manifest.json"}
actual_files = set(os.listdir(out_dir))
assert actual_files == expected_files, f"unexpected files in downloads/: {sorted(actual_files)} vs {sorted(expected_files)}"

total_bytes = 0
for entry in sorted(actual_files):
    full_path = os.path.join(out_dir, entry)
    assert os.path.isfile(full_path), f"unexpected non-file in downloads/: {entry}"
    assert not entry.startswith("."), f"hidden file forbidden in downloads/: {entry}"
    assert ":Zone.Identifier" not in entry, f"Zone.Identifier forbidden: {entry}"
    sz = os.path.getsize(full_path)
    total_bytes += sz
    if entry.endswith(".tar.gz"):
        assert 0 < sz <= max_single, f"{entry} exceeds single archive cap: {sz} > {max_single}"

assert total_bytes <= max_total, f"total downloads bytes {total_bytes} exceeds cap {max_total}"

manifest_path = os.path.join(out_dir, "manifest.json")
assert os.path.getsize(manifest_path) <= max_manifest, "manifest.json exceeds 64 KiB cap"
sums_path = os.path.join(out_dir, "SHA256SUMS")
assert os.path.getsize(sums_path) <= max_sums, "SHA256SUMS exceeds 8 KiB cap"

manifest = json.load(open(manifest_path, "r", encoding="utf-8"))
assert manifest["schema_version"] == 1
assert manifest["bundle_version"] == bundle_ver
assert manifest["arlog_version"] == arlog_ver
assert len(manifest["artifacts"]) == 2
assert len(manifest["skills"]) == 6

hex_re = re.compile(r"^[0-9a-f]{64}$")
for art in manifest["artifacts"]:
    fn = art["filename"]
    assert art["url"] == f"/downloads/{fn}"
    assert hex_re.match(art["sha256"]), f"invalid sha256 in manifest for {fn}"
    fp = os.path.join(out_dir, fn)
    raw = open(fp, "rb").read()
    assert len(raw) == art["size_bytes"], f"size mismatch for {fn}"
    assert hashlib.sha256(raw).hexdigest() == art["sha256"], f"sha256 mismatch for {fn}"

required_skills = [
    "req-analyzer",
    "jit-spec",
    "spec-implement",
    "redteam-review",
    "session-handoff",
    "arlog-ops",
]

with tarfile.open(os.path.join(out_dir, skills_arc), "r:gz") as tf:
    names = tf.getnames()
    for n in names:
        assert not n.startswith("/"), f"absolute path in {skills_arc}: {n}"
        assert ".." not in n.split("/"), f"traversal segment in {skills_arc}: {n}"
        assert ":Zone.Identifier" not in n, f"Zone.Identifier in {skills_arc}: {n}"
    joined = set(names)
    root = names[0].split("/")[0]
    assert f"{root}/install.sh" in joined, f"missing install.sh in {skills_arc}"
    assert f"{root}/README.md" in joined, f"missing README.md in {skills_arc}"
    assert f"{root}/bin/arlog" not in joined, f"unexpected bin/arlog in {skills_arc}"
    assert f"{root}/skills/arlog-ops/references/cli.md" in joined, f"missing arlog-ops/references/cli.md in {skills_arc}"
    for sk in required_skills:
        member_path = f"{root}/skills/{sk}/SKILL.md"
        assert member_path in joined, f"missing skill {sk} in {skills_arc}"
        arc_bytes = tf.extractfile(member_path).read()
        ssr_path = os.path.join(ssr_skills_dir, sk, "SKILL.md")
        assert os.path.isfile(ssr_path), f"missing synced SSR preview: {ssr_path}"
        ssr_bytes = open(ssr_path, "rb").read()
        assert arc_bytes == ssr_bytes, f"SSR preview drift detected for {sk}/SKILL.md"

print(f"OK: verified manifest, SHA256SUMS, 6-skill archive & SSR previews (total={total_bytes} B <= {max_total} B)")
PY

  # 3. Installer hardening & mock-server verification
  echo "==> Running installer argument-guard, HTTPS-default & mock-server SHA-256 verification"
  local sandbox
  sandbox="$(mktemp -d)"
  local srv_pid=""
  local tsrv_pid=""
  cleanup_verify_sandbox() {
    if [[ -n "${srv_pid:-}" ]]; then
      kill "${srv_pid}" 2>/dev/null || true
      wait "${srv_pid}" 2>/dev/null || true
    fi
    if [[ -n "${tsrv_pid:-}" ]]; then
      kill "${tsrv_pid}" 2>/dev/null || true
      wait "${tsrv_pid}" 2>/dev/null || true
    fi
    if [[ -n "${sandbox:-}" ]]; then
      rm -rf "${sandbox}"
    fi
  }
  trap cleanup_verify_sandbox EXIT

  # 3a. Missing option values must fail cleanly (exit 2, readable message, no unbound variable)
  for flag in --base-url --mode --skills-dir; do
    set +e
    local err_out
    err_out="$(bash "${OUT_DIR}/${INSTALLER_NAME}" "${flag}" 2>&1)"
    local rc_arg=$?
    set -e
    if [[ "${rc_arg}" -ne 2 ]]; then
      echo "ERROR: ${flag} without value exited ${rc_arg} (expected 2)" >&2
      exit 1
    fi
    if [[ "${err_out}" == *"unbound variable"* || "${err_out}" != *"requires a value"* ]]; then
      echo "ERROR: unexpected error output for ${flag}: ${err_out}" >&2
      exit 1
    fi
  done

  # 3b. Plain http:// must be rejected unless --allow-insecure-http is passed
  set +e
  local http_err
  http_err="$(bash "${OUT_DIR}/${INSTALLER_NAME}" --base-url "http://127.0.0.1:1" --skills-dir "${sandbox}/http-denied" 2>&1)"
  local rc_http=$?
  set -e
  if [[ "${rc_http}" -ne 2 ]]; then
    echo "ERROR: installer accepted plain http:// without --allow-insecure-http (rc=${rc_http})" >&2
    exit 1
  fi
  if [[ "${http_err}" != *"--allow-insecure-http"* ]]; then
    echo "ERROR: expected HTTPS rejection message, got: ${http_err}" >&2
    exit 1
  fi
  [[ ! -e "${sandbox}/http-denied" ]]

  local port_file="${sandbox}/port"
  python3 - "${OUT_DIR}" "${port_file}" <<'PY' &
import http.server, os, socketserver, sys

downloads_dir, port_file = sys.argv[1], sys.argv[2]

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        if self.path.startswith("/downloads/"):
            rel = self.path[len("/downloads/"):]
            rel_path = os.path.join(downloads_dir, os.path.basename(rel))
        else:
            self.send_response(404)
            self.end_headers()
            return
        if not os.path.isfile(rel_path):
            self.send_response(404)
            self.end_headers()
            return
        data = open(rel_path, "rb").read()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

srv = socketserver.TCPServer(("127.0.0.1", 0), Handler)
with open(port_file + ".tmp", "w", encoding="utf-8") as f:
    f.write(str(srv.server_address[1]))
os.replace(port_file + ".tmp", port_file)
srv.serve_forever()
PY
  srv_pid=$!

  for _ in $(seq 1 30); do
    [[ -f "${port_file}" ]] && break
    sleep 0.1
  done
  local port
  port="$(cat "${port_file}")"

  # 3c. Happy path: 6-skill install with --allow-insecure-http into sandbox
  local install_out
  install_out="$(bash "${OUT_DIR}/${INSTALLER_NAME}" \
    --base-url "http://127.0.0.1:${port}" \
    --allow-insecure-http \
    --skills-dir "${sandbox}/skills")"

  for sk in "${REQUIRED_SKILLS[@]}"; do
    [[ -f "${sandbox}/skills/${sk}/SKILL.md" ]]
  done
  [[ -f "${sandbox}/skills/arlog-ops/references/cli.md" ]]
  if [[ "${install_out}" != *"arlog skill install --gemini --force"* ]]; then
    echo "ERROR: post-install output missing arlog-ops drift-sync note" >&2
    exit 1
  fi

  # 3d. Negative path: tampered archive must fail SHA-256 and leave target dir untouched
  local tamper_root="${sandbox}/tamper_srv"
  mkdir -p "${tamper_root}"
  cp "${OUT_DIR}/${CHECKSUM_FILE}" "${tamper_root}/${CHECKSUM_FILE}"
  printf 'corrupted-bytes' > "${tamper_root}/${SKILLS_ARCHIVE}"
  local tamper_port_file="${sandbox}/tport"
  python3 - "${tamper_root}" "${tamper_port_file}" <<'PY' &
import http.server, os, socketserver, sys
root, pf = sys.argv[1], sys.argv[2]
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        if not self.path.startswith("/downloads/"):
            self.send_response(404); self.end_headers(); return
        p = os.path.join(root, os.path.basename(self.path))
        if not os.path.isfile(p):
            self.send_response(404); self.end_headers(); return
        d = open(p, "rb").read()
        self.send_response(200); self.send_header("Content-Length", str(len(d))); self.end_headers(); self.wfile.write(d)
s = socketserver.TCPServer(("127.0.0.1", 0), H)
with open(pf + ".tmp", "w") as f: f.write(str(s.server_address[1]))
os.replace(pf + ".tmp", pf)
s.serve_forever()
PY
  tsrv_pid=$!
  for _ in $(seq 1 30); do [[ -f "${tamper_port_file}" ]] && break; sleep 0.1; done
  local tport
  tport="$(cat "${tamper_port_file}")"

  set +e
  bash "${OUT_DIR}/${INSTALLER_NAME}" \
    --base-url "http://127.0.0.1:${tport}" \
    --allow-insecure-http \
    --skills-dir "${sandbox}/tamper-skills" >/dev/null 2>&1
  local rc_tamper=$?
  set -e

  if [[ "${rc_tamper}" -eq 0 ]]; then
    echo "ERROR: installer accepted SHA-256 mismatched archive!" >&2
    exit 1
  fi
  [[ ! -e "${sandbox}/tamper-skills/req-analyzer" ]]
  [[ ! -e "${sandbox}/tamper-skills/arlog-ops" ]]

  echo "==> Hardened installer & mock-server oracle passed."
}

if [[ "${MODE}" == "build" ]]; then
  build_bundle
else
  verify_bundle
fi
