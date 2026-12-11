#!/usr/bin/env bash
# Deterministic packager and verifier for the Mission Control `/arlog` AI Tooling bundle
# (arlog v2.2.0 static-PIE Linux x86_64 binary with built-in arlog-ops skill + 5 workflow skills).
#
# Usage:
#   bash scripts/package-arlog-bundle.sh --build [--arlog-bin PATH] [--skills-dir PATH]
#   bash scripts/package-arlog-bundle.sh --verify

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${REPO_ROOT}/web-ui/public/downloads"

BUNDLE_VERSION="2.2.0"
ARLOG_VERSION="2.2.0"
FULL_ARCHIVE="arlog-v${ARLOG_VERSION}-linux-x86_64-bundle.tar.gz"
SKILLS_ARCHIVE="agent-skills-v${BUNDLE_VERSION}.tar.gz"
INSTALLER_NAME="install.sh"
CHECKSUM_FILE="SHA256SUMS"
MANIFEST_FILE="manifest.json"

MAX_TOTAL_BYTES=4194304
MAX_SINGLE_ARCHIVE_BYTES=3145728
MAX_MANIFEST_BYTES=65536
MAX_SHA256SUMS_BYTES=8192

REQUIRED_SKILLS=(
  "req-analyzer"
  "jit-spec"
  "spec-implement"
  "redteam-review"
  "session-handoff"
)

MODE=""
ARLOG_BIN="${ARLOG_BIN:-/home/izenberk/.local/bin/arlog}"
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
    --arlog-bin)
      ARLOG_BIN="$2"
      shift 2
      ;;
    --skills-dir)
      SKILLS_DIR="$2"
      shift 2
      ;;
    -h|--help)
      echo "Usage: $0 (--build [--arlog-bin PATH] [--skills-dir PATH] | --verify)"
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
  local include_bin="$2"
  cat > "${dest}" <<EOF
#!/usr/bin/env bash
# Offline/extracted installer for the arlog v${ARLOG_VERSION} + Global Agent Skills bundle.
set -euo pipefail

SCRIPT_DIR="\$(cd "\$(dirname "\${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="\${BIN_DIR:-\${HOME}/.local/bin}"
SKILLS_DIR="\${SKILLS_DIR:-\${HOME}/.gemini/config/skills}"
INCLUDE_BIN="${include_bin}"

while [[ \$# -gt 0 ]]; do
  case "\$1" in
    --bin-dir)
      BIN_DIR="\$2"
      shift 2
      ;;
    --skills-dir)
      SKILLS_DIR="\$2"
      shift 2
      ;;
    --skills-only)
      INCLUDE_BIN="0"
      shift
      ;;
    -h|--help)
      echo "Usage: ./install.sh [--bin-dir DIR] [--skills-dir DIR] [--skills-only]"
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: \$1" >&2
      exit 2
      ;;
  esac
done

if [[ "\${INCLUDE_BIN}" == "1" && -f "\${SCRIPT_DIR}/bin/arlog" ]]; then
  mkdir -p "\${BIN_DIR}"
  install -m 0755 "\${SCRIPT_DIR}/bin/arlog" "\${BIN_DIR}/arlog"
  echo "Installed arlog binary -> \${BIN_DIR}/arlog"
fi

if [[ -d "\${SCRIPT_DIR}/skills" ]]; then
  mkdir -p "\${SKILLS_DIR}"
  for skill_path in "\${SCRIPT_DIR}/skills"/*; do
    [[ -d "\${skill_path}" ]] || continue
    skill_name="\$(basename "\${skill_path}")"
    rm -rf "\${SKILLS_DIR}/\${skill_name}"
    cp -R "\${skill_path}" "\${SKILLS_DIR}/\${skill_name}"
    echo "Installed global skill -> \${SKILLS_DIR}/\${skill_name}"
  done
fi

if [[ "\${INCLUDE_BIN}" == "1" && -x "\${BIN_DIR}/arlog" ]]; then
  "\${BIN_DIR}/arlog" skill install --dir "\${SKILLS_DIR}" --force
  echo "Installed built-in arlog-ops skill -> \${SKILLS_DIR}/arlog-ops/ (SKILL.md + references/cli.md)"
else
  echo "Note: arlog-ops ships inside the arlog binary. After installing arlog, run:"
  echo "  arlog skill install --dir \"\${SKILLS_DIR}\" --force  # or --gemini / --claude / --codex / --project"
fi

echo "Done. Ensure \${BIN_DIR} is on PATH and run: arlog --version"
EOF
  chmod 0755 "${dest}"
}

write_bundle_readme() {
  local dest="$1"
  local kind="$2"
  cat > "${dest}" <<EOF
# arlog v${ARLOG_VERSION} + Global Agent Skills Bundle (${kind})

Packaged from Rust Systems Mission Control (\`/arlog\` & \`/docs\`).

## Contents
- \`skills/\`: 5 Global engineering workflow skills:
  - \`req-analyzer\` — Systems requirements analyzer producing locked Requirements Briefs
  - \`jit-spec\` — Just-in-time falsifiable technical specification architect
  - \`spec-implement\` — Fail-closed spec implementer enforcing AGENTS.md ownership & quality gates
  - \`redteam-review\` — Adversarial auditor & edge-case oracle generator
  - \`session-handoff\` — Compact cross-session state compressor
$(if [[ "${kind}" == "full-linux-x86_64" ]]; then
  echo "- \`bin/arlog\`: Static-PIE Linux x86_64 \`arlog\` v${ARLOG_VERSION} CLI + stdio MCP server binary (includes built-in \`arlog-ops\` skill installed via \`arlog skill install\`)"
else
  echo "- Note: \`arlog-ops\` ships inside the \`arlog\` v${ARLOG_VERSION} repository/binary. Install it with \`arlog skill install --gemini\` (or \`--claude\` / \`--codex\` / \`--project\` / \`--dir <PATH>\`)."
fi)
- \`install.sh\`: Offline installer for this extracted archive

## Quick Install
\`\`\`bash
./install.sh
# Or customize targets:
./install.sh --bin-dir "\$HOME/.local/bin" --skills-dir "\$HOME/.gemini/config/skills"
\`\`\`

## Quick Start (inside any git repository)
\`\`\`bash
arlog init
arlog goal "Implement slice X with OS-verified proof"
arlog verify
arlog status --handoff
\`\`\`
EOF
}

write_standalone_installer() {
  local dest="$1"
  cat > "${dest}" <<EOF
#!/usr/bin/env bash
# Verified remote installer for arlog v${ARLOG_VERSION} + Global Agent Skills bundle.
# Verifies SHA-256 against SHA256SUMS before extracting or writing any target files.
set -euo pipefail

BASE_URL="\${BASE_URL:-}"
MODE="\${MODE:-auto}"
BIN_DIR="\${BIN_DIR:-\${HOME}/.local/bin}"
SKILLS_DIR="\${SKILLS_DIR:-\${HOME}/.gemini/config/skills}"

FULL_ARCHIVE="${FULL_ARCHIVE}"
SKILLS_ARCHIVE="${SKILLS_ARCHIVE}"
MAX_SHA256SUMS_BYTES=${MAX_SHA256SUMS_BYTES}
MAX_ARCHIVE_BYTES=${MAX_SINGLE_ARCHIVE_BYTES}

while [[ \$# -gt 0 ]]; do
  case "\$1" in
    --base-url)
      BASE_URL="\$2"
      shift 2
      ;;
    --mode)
      MODE="\$2"
      shift 2
      ;;
    --bin-dir)
      BIN_DIR="\$2"
      shift 2
      ;;
    --skills-dir)
      SKILLS_DIR="\$2"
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
      echo "ERROR: unknown argument: \$1" >&2
      exit 2
      ;;
  esac
done

if [[ -z "\${BASE_URL}" ]]; then
  echo "ERROR: --base-url (or BASE_URL) is required, e.g. BASE_URL=https://your-host.example" >&2
  exit 2
fi

if [[ ! "\${BASE_URL}" =~ ^https?://[A-Za-z0-9._:-]+$ ]]; then
  echo "ERROR: invalid BASE_URL format (expected scheme://host[:port]): \${BASE_URL}" >&2
  exit 2
fi

if [[ "\${MODE}" == "auto" ]]; then
  os="\$(uname -s)"
  arch="\$(uname -m)"
  if [[ "\${os}" == "Linux" && "\${arch}" == "x86_64" ]]; then
    MODE="full"
  else
    echo "INFO: detected \${os}/\${arch}; selecting portable skills-only archive (build arlog from source on non-Linux-x86_64)."
    MODE="skills-only"
  fi
fi

case "\${MODE}" in
  full)
    TARGET_ARCHIVE="\${FULL_ARCHIVE}"
    ;;
  skills-only)
    TARGET_ARCHIVE="\${SKILLS_ARCHIVE}"
    ;;
  *)
    echo "ERROR: invalid --mode '\${MODE}' (expected auto, full, or skills-only)" >&2
    exit 2
    ;;
esac

TMP_DIR="\$(mktemp -d)"
cleanup() {
  rm -rf "\${TMP_DIR}"
}
trap cleanup EXIT

echo "==> Fetching SHA256SUMS from \${BASE_URL}/downloads/SHA256SUMS"
curl -fsSL --proto '=http,https' --max-filesize "\${MAX_SHA256SUMS_BYTES}" \
  "\${BASE_URL}/downloads/SHA256SUMS" -o "\${TMP_DIR}/SHA256SUMS"

EXPECTED_LINE="\$(awk -v f="\${TARGET_ARCHIVE}" '\$2 == f && NF == 2 { print; exit }' "\${TMP_DIR}/SHA256SUMS")"
if [[ -z "\${EXPECTED_LINE}" ]]; then
  echo "ERROR: SHA256SUMS does not contain an entry for \${TARGET_ARCHIVE}" >&2
  exit 1
fi
printf '%s\n' "\${EXPECTED_LINE}" > "\${TMP_DIR}/expected.sha256"

echo "==> Downloading \${TARGET_ARCHIVE}"
curl -fsSL --proto '=http,https' --max-filesize "\${MAX_ARCHIVE_BYTES}" \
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

if [[ "\${MODE}" == "full" ]]; then
  "\${EXTRACT_ROOT}/install.sh" --bin-dir "\${BIN_DIR}" --skills-dir "\${SKILLS_DIR}"
else
  "\${EXTRACT_ROOT}/install.sh" --skills-dir "\${SKILLS_DIR}" --skills-only
fi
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

build_bundle() {
  if [[ ! -x "${ARLOG_BIN}" ]]; then
    echo "ERROR: arlog binary not found or not executable: ${ARLOG_BIN}" >&2
    exit 1
  fi

  local detected_version
  detected_version="$("${ARLOG_BIN}" --version | awk '{print $2}')"
  if [[ "${detected_version}" != "${ARLOG_VERSION}" ]]; then
    echo "ERROR: expected arlog ${ARLOG_VERSION}, found '${detected_version}'" >&2
    exit 1
  fi

  local tmp_stage
  tmp_stage="$(mktemp -d)"
  # shellcheck disable=SC2064
  trap "rm -rf '${tmp_stage}'" EXIT

  mkdir -p "${OUT_DIR}"
  rm -f "${OUT_DIR}"/arlog-v*-linux-x86_64-bundle.tar.gz "${OUT_DIR}"/agent-skills-v*.tar.gz

  # 1. Stage Full Linux x86_64 bundle
  local full_dir="${tmp_stage}/arlog-v${ARLOG_VERSION}-linux-x86_64-bundle"
  mkdir -p "${full_dir}/bin"
  install -m 0755 "${ARLOG_BIN}" "${full_dir}/bin/arlog"
  copy_clean_skills "${full_dir}/skills"
  write_inner_install_script "${full_dir}/install.sh" "1"
  write_bundle_readme "${full_dir}/README.md" "full-linux-x86_64"

  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='UTC 2026-12-11 00:00:00' \
    -C "${tmp_stage}" -cf - "arlog-v${ARLOG_VERSION}-linux-x86_64-bundle" \
    | gzip -9 -n > "${OUT_DIR}/${FULL_ARCHIVE}"

  # 2. Stage Portable Skills-only archive
  local skills_stage="${tmp_stage}/agent-skills-v${BUNDLE_VERSION}"
  mkdir -p "${skills_stage}"
  copy_clean_skills "${skills_stage}/skills"
  write_inner_install_script "${skills_stage}/install.sh" "0"
  write_bundle_readme "${skills_stage}/README.md" "skills-only"

  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime='UTC 2026-12-11 00:00:00' \
    -C "${tmp_stage}" -cf - "agent-skills-v${BUNDLE_VERSION}" \
    | gzip -9 -n > "${OUT_DIR}/${SKILLS_ARCHIVE}"

  # 3. Standalone remote installer
  write_standalone_installer "${OUT_DIR}/${INSTALLER_NAME}"

  # 4. SHA256SUMS
  (
    cd "${OUT_DIR}"
    sha256sum "${FULL_ARCHIVE}" "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" > "${CHECKSUM_FILE}"
  )

  # 5. Machine-readable manifest.json
  python3 - "${OUT_DIR}" "${BUNDLE_VERSION}" "${ARLOG_VERSION}" "${FULL_ARCHIVE}" "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" "${skills_stage}/skills" <<'PY'
import hashlib, json, os, sys
from datetime import datetime, timezone

out_dir, bundle_ver, arlog_ver, full_arc, skills_arc, installer, skills_root = sys.argv[1:8]

def file_meta(name):
    p = os.path.join(out_dir, name)
    data = open(p, "rb").read()
    return len(data), hashlib.sha256(data).hexdigest()

full_sz, full_sha = file_meta(full_arc)
skills_sz, skills_sha = file_meta(skills_arc)
inst_sz, inst_sha = file_meta(installer)

skill_stages = {
    "req-analyzer": "Phase 1 · Requirements Brief",
    "jit-spec": "Phase 2 · Technical Spec",
    "spec-implement": "Phase 3 · Fail-Closed Implement",
    "redteam-review": "Phase 4 · Adversarial Audit",
    "session-handoff": "Phase 5 · Context Handoff",
}

skills_list = []
for name, stage in skill_stages.items():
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
            "id": "arlog-bundle-linux-x86_64",
            "filename": full_arc,
            "url": f"/downloads/{full_arc}",
            "platform": "linux-x86_64 (static-pie)",
            "kind": "full_bundle",
            "size_bytes": full_sz,
            "sha256": full_sha,
        },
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
            "id": "arlog-installer-sh",
            "filename": installer,
            "url": f"/downloads/{installer}",
            "platform": "POSIX bash + curl + sha256sum",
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
  echo "==> Built arlog tooling bundle artifacts in ${OUT_DIR}"
  verify_bundle
}

verify_bundle() {
  echo "==> Verifying arlog tooling bundle integrity in ${OUT_DIR}"
  bash -n "${BASH_SOURCE[0]}"
  bash -n "${OUT_DIR}/${INSTALLER_NAME}"

  for req in "${FULL_ARCHIVE}" "${SKILLS_ARCHIVE}" "${INSTALLER_NAME}" "${CHECKSUM_FILE}" "${MANIFEST_FILE}"; do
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

  # 2. Verify caps, manifest parity, and archive entry hygiene
  python3 - "${OUT_DIR}" "${MAX_TOTAL_BYTES}" "${MAX_SINGLE_ARCHIVE_BYTES}" "${MAX_MANIFEST_BYTES}" "${MAX_SHA256SUMS_BYTES}" "${FULL_ARCHIVE}" "${SKILLS_ARCHIVE}" <<'PY'
import hashlib, json, os, re, sys, tarfile

out_dir = sys.argv[1]
max_total = int(sys.argv[2])
max_single = int(sys.argv[3])
max_manifest = int(sys.argv[4])
max_sums = int(sys.argv[5])
full_arc = sys.argv[6]
skills_arc = sys.argv[7]

total_bytes = 0
for entry in sorted(os.listdir(out_dir)):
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
assert len(manifest["artifacts"]) == 3
assert len(manifest["skills"]) == 5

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
]

for arc_name, expect_bin in [(full_arc, True), (skills_arc, False)]:
    with tarfile.open(os.path.join(out_dir, arc_name), "r:gz") as tf:
        names = tf.getnames()
        for n in names:
            assert not n.startswith("/"), f"absolute path in {arc_name}: {n}"
            assert ".." not in n.split("/"), f"traversal segment in {arc_name}: {n}"
            assert ":Zone.Identifier" not in n, f"Zone.Identifier in {arc_name}: {n}"
        joined = set(names)
        root = names[0].split("/")[0]
        assert f"{root}/install.sh" in joined, f"missing install.sh in {arc_name}"
        assert f"{root}/README.md" in joined, f"missing README.md in {arc_name}"
        if expect_bin:
            assert f"{root}/bin/arlog" in joined, f"missing bin/arlog in {arc_name}"
        else:
            assert f"{root}/bin/arlog" not in joined, f"unexpected bin/arlog in {arc_name}"
        assert not any(
            n == f"{root}/skills/arlog-ops" or n.startswith(f"{root}/skills/arlog-ops/")
            for n in names
        ), f"arlog-ops must not be bundled in {arc_name} (shipped via arlog skill install)"
        for sk in required_skills:
            assert f"{root}/skills/{sk}/SKILL.md" in joined, f"missing skill {sk} in {arc_name}"

print(f"OK: verified manifest, SHA256SUMS, and both archives (total={total_bytes} B <= {max_total} B)")
PY

  # 3. Oracle 4: End-to-end installer test against local mock HTTP server (valid + tampered SHA-256)
  echo "==> Running mock-server installer verification (valid + tampered SHA-256)"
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

  local port_file="${sandbox}/port"
  python3 - "${OUT_DIR}" "${port_file}" <<'PY' &
import http.server, os, socketserver, sys

downloads_dir, port_file = sys.argv[1], sys.argv[2]

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        if self.path.startswith("/tamper/downloads/"):
            rel = self.path[len("/tamper/downloads/"):]
            if rel.endswith(".tar.gz"):
                body = b"corrupted-archive-bytes"
                self.send_response(200)
                self.send_header("Content-Type", "application/gzip")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            rel_path = os.path.join(downloads_dir, os.path.basename(rel))
        elif self.path.startswith("/downloads/"):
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

  # Happy path 1: full install into sandbox bin + skills dirs (arlog binary installs arlog-ops)
  bash "${OUT_DIR}/${INSTALLER_NAME}" \
    --base-url "http://127.0.0.1:${port}" \
    --mode full \
    --bin-dir "${sandbox}/bin" \
    --skills-dir "${sandbox}/skills" >/dev/null

  [[ -x "${sandbox}/bin/arlog" ]]
  [[ "$("${sandbox}/bin/arlog" --version)" == "arlog ${ARLOG_VERSION}" ]]
  for sk in "${REQUIRED_SKILLS[@]}"; do
    [[ -f "${sandbox}/skills/${sk}/SKILL.md" ]]
  done
  [[ -f "${sandbox}/skills/arlog-ops/SKILL.md" ]]
  [[ -f "${sandbox}/skills/arlog-ops/references/cli.md" ]]

  # Happy path 2: skills-only install (5 workflow skills only; no binary or arlog-ops)
  bash "${OUT_DIR}/${INSTALLER_NAME}" \
    --base-url "http://127.0.0.1:${port}" \
    --mode skills-only \
    --bin-dir "${sandbox}/skills-only-bin" \
    --skills-dir "${sandbox}/skills-only" >/dev/null

  [[ ! -e "${sandbox}/skills-only-bin/arlog" ]]
  for sk in "${REQUIRED_SKILLS[@]}"; do
    [[ -f "${sandbox}/skills-only/${sk}/SKILL.md" ]]
  done
  [[ ! -e "${sandbox}/skills-only/arlog-ops" ]]

  # Negative path: tampered archive must fail SHA-256 and leave clean target dirs untouched
  set +e
  bash "${OUT_DIR}/${INSTALLER_NAME}" \
    --base-url "http://127.0.0.1:${port}/tamper" \
    --mode full \
    --bin-dir "${sandbox}/tamper-bin" \
    --skills-dir "${sandbox}/tamper-skills" >/dev/null 2>&1
  local rc_tamper=$?
  set -e
  if [[ "${rc_tamper}" -eq 0 ]]; then
    echo "ERROR: installer accepted tampered archive!" >&2
    exit 1
  fi
  [[ ! -e "${sandbox}/tamper-bin/arlog" ]]
  [[ ! -e "${sandbox}/tamper-skills/req-analyzer" ]]
  [[ ! -e "${sandbox}/tamper-skills/arlog-ops" ]]

  # Also test via tampered SHA256SUMS directly (valid base-url regex without path)
  local tamper_root="${sandbox}/tamper_srv"
  mkdir -p "${tamper_root}"
  cp "${OUT_DIR}/${CHECKSUM_FILE}" "${tamper_root}/${CHECKSUM_FILE}"
  printf 'corrupted-bytes' > "${tamper_root}/${FULL_ARCHIVE}"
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
    --mode full \
    --bin-dir "${sandbox}/tamper2-bin" \
    --skills-dir "${sandbox}/tamper2-skills" >/dev/null 2>&1
  local rc_tamper2=$?
  set -e
  kill "${tsrv_pid}" 2>/dev/null || true
  wait "${tsrv_pid}" 2>/dev/null || true

  if [[ "${rc_tamper2}" -eq 0 ]]; then
    echo "ERROR: installer accepted SHA-256 mismatched archive!" >&2
    exit 1
  fi
  [[ ! -e "${sandbox}/tamper2-bin/arlog" ]]
  [[ ! -e "${sandbox}/tamper2-skills/req-analyzer" ]]
  [[ ! -e "${sandbox}/tamper2-skills/arlog-ops" ]]

  echo "==> Installer mock-server oracle passed."
}

if [[ "${MODE}" == "build" ]]; then
  build_bundle
else
  verify_bundle
fi
