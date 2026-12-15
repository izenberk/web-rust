#!/usr/bin/env bash
# Deterministic Spec 06 & Spec 19 acceptance & red-team test suite for CI/release workflows,
# systemd templates (app + pull updater timer), secret hygiene, and end-to-end mock-server
# verification of deploy-pull.sh (idempotency, flock, auto-rollback & failed-SHA quarantine).

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DEPLOY_SCRIPT="${REPO_ROOT}/ops/scripts/deploy-pull.sh"
CI_WORKFLOW="${REPO_ROOT}/.github/workflows/ci.yml"
RELEASE_WORKFLOW="${REPO_ROOT}/.github/workflows/release.yml"
SERVICE_TEMPLATE="${REPO_ROOT}/ops/systemd/mission-control.service.template"
UPDATER_SERVICE_TEMPLATE="${REPO_ROOT}/ops/systemd/mission-control-updater.service.template"
UPDATER_TIMER_TEMPLATE="${REPO_ROOT}/ops/systemd/mission-control-updater.timer.template"
ENV_EXAMPLE="${REPO_ROOT}/.env.example"

echo "==> Oracle 1: Shell syntax and strict YAML GitHub CI & release workflow integrity"
bash -n "${DEPLOY_SCRIPT}"
bash -n "${BASH_SOURCE[0]}"

python3 -c '
import re, sys

ci_path, rel_path = sys.argv[1], sys.argv[2]
ci_text = open(ci_path, "r", encoding="utf-8").read()
rel_text = open(rel_path, "r", encoding="utf-8").read()

try:
    import yaml  # type: ignore
    ci_doc = yaml.safe_load(ci_text)
    assert isinstance(ci_doc, dict) and "jobs" in ci_doc, "ci.yml must parse as a workflow mapping"
    assert ci_doc["permissions"]["contents"] == "read", "ci.yml must be read-only"
    assert "verify" in ci_doc["jobs"], "ci.yml must define verify job"

    rel_doc = yaml.safe_load(rel_text)
    assert isinstance(rel_doc, dict) and "jobs" in rel_doc, "release.yml must parse as a workflow mapping"
    assert "build" in rel_doc["jobs"] and "publish" in rel_doc["jobs"], "release.yml must split build and publish jobs"
    assert rel_doc["jobs"]["build"]["permissions"]["contents"] == "read", "build job must be read-only"
    assert rel_doc["jobs"]["publish"]["permissions"]["contents"] == "write", "publish job must hold contents: write"
except ModuleNotFoundError:
    pass

ci_required = [
    "contents: read",
    "actions/checkout@v4",
    "persist-credentials: false",
    "bash scripts/package-arlog-bundle.sh --verify",
    "npm run typecheck",
    "npm run test",
    "npm run build",
    "cargo fmt --all -- --check",
    "cargo clippy --workspace --all-targets --locked -- -D warnings",
    "cargo test --workspace --locked",
    "bash ops/scripts/test-deploy-pull.sh",
]
for m in ci_required:
    assert m in ci_text, f"ci.yml missing required marker: {m}"
assert "contents: write" not in ci_text, "ci.yml must not request write permissions"

rel_required = [
    "workflow_dispatch:",
    "contents: write",
    "actions/checkout@v4",
    "persist-credentials: false",
    "dtolnay/rust-toolchain@stable",
    "Swatinem/rust-cache@v2",
    "softprops/action-gh-release@v2",
    "tag_name: ${{ needs.build.outputs.release_tag }}",
    "fail_on_unmatched_files: true",
    "secrets.GITHUB_TOKEN",
    "x86_64-unknown-linux-musl",
    "npm run build",
    "test -s dist/index.html",
    "bash ops/scripts/test-deploy-pull.sh",
    "/tools/agent-skills",
    "mission-control-linux-x86_64",
    "mission-control-linux-x86_64.sha256",
]
for m in rel_required:
    assert m in rel_text, f"release.yml missing required marker: {m}"

assert rel_text.index("npm run build") < rel_text.index("cargo build --release"), \
    "release.yml must build web-ui before cargo build --release"

for label, text in [("ci.yml", ci_text), ("release.yml", rel_text)]:
    forbidden = re.findall(r"(?im)\b(ssh|scp|rsync|ssh-keyscan|appleboy/ssh-action)\b", text)
    assert not forbidden, f"{label} must not contain SSH/push tooling: {forbidden}"
' "${CI_WORKFLOW}" "${RELEASE_WORKFLOW}"

echo "==> Oracle 2: Systemd sandboxing, updater timer & cgroup resource bounds"
python3 -c '
import sys
svc_text = open(sys.argv[1], "r", encoding="utf-8").read()
upd_svc_text = open(sys.argv[2], "r", encoding="utf-8").read()
upd_tmr_text = open(sys.argv[3], "r", encoding="utf-8").read()

svc_required = [
    "Type=simple",
    "User=<VPS_USER>",
    "WorkingDirectory=/opt/mission-control",
    "EnvironmentFile=/opt/mission-control/.env",
    "ExecStart=/opt/mission-control/app",
    "Restart=always",
    "RestartSec=3",
    "NoNewPrivileges=true",
    "ProtectSystem=strict",
    "ProtectHome=true",
    "PrivateTmp=true",
    "ProtectKernelTunables=true",
    "ProtectControlGroups=true",
    "ReadWritePaths=/opt/mission-control",
    "MemoryHigh=512M",
    "MemoryMax=1G",
    "CPUQuota=180%",
    "TasksMax=64",
    "LimitNOFILE=4096",
]
for item in svc_required:
    assert item in svc_text, f"service template missing required directive: {item}"

upd_svc_required = [
    "Type=oneshot",
    "User=<VPS_USER>",
    "Environment=GITHUB_REPO=<GITHUB_OWNER>/<GITHUB_REPO>",
    "Environment=AUTO_ROLLBACK=1",
    "ExecStart=/opt/mission-control/deploy-pull.sh latest",
    "TimeoutStartSec=180",
    "ProtectSystem=strict",
    "ProtectHome=true",
    "PrivateTmp=true",
    "ReadWritePaths=/opt/mission-control",
    "MemoryMax=256M",
    "CPUQuota=50%",
    "TasksMax=32",
]
for item in upd_svc_required:
    assert item in upd_svc_text, f"updater service template missing required directive: {item}"
upd_active_lines = [
    ln.strip() for ln in upd_svc_text.splitlines() if ln.strip() and not ln.strip().startswith("#")
]
assert "NoNewPrivileges=true" not in upd_active_lines, \
    "updater service must omit NoNewPrivileges=true so sudo systemctl restart works"
assert "RestrictSUIDSGID=true" not in upd_active_lines, \
    "updater service must omit RestrictSUIDSGID=true so setuid sudo works"

upd_tmr_required = [
    "OnBootSec=2min",
    "OnUnitActiveSec=3min",
    "RandomizedDelaySec=30s",
    "Persistent=true",
    "Unit=mission-control-updater.service",
    "WantedBy=timers.target",
]
for item in upd_tmr_required:
    assert item in upd_tmr_text, f"updater timer template missing required directive: {item}"
' "${SERVICE_TEMPLATE}" "${UPDATER_SERVICE_TEMPLATE}" "${UPDATER_TIMER_TEMPLATE}"

echo "==> Oracle 3: Zero hardcoded secrets & placeholder hygiene scan"
python3 -c '
import re, sys

files = sys.argv[1:]
pat_secret = re.compile(r"(ghp_[A-Za-z0-9]{10,}|github_pat_[A-Za-z0-9_]{10,}|BEGIN [A-Z ]*PRIVATE KEY)")
pat_ipv4 = re.compile(r"\b(\d{1,3}(?:\.\d{1,3}){3})\b")

for p in files:
    text = open(p, "r", encoding="utf-8").read()
    m = pat_secret.search(text)
    assert not m, f"secret pattern found in {p}: {m.group(0)}"
    for ip in pat_ipv4.findall(text):
        assert ip == "127.0.0.1", f"non-loopback hardcoded IPv4 {ip} found in {p}"
' "${CI_WORKFLOW}" "${RELEASE_WORKFLOW}" "${SERVICE_TEMPLATE}" "${UPDATER_SERVICE_TEMPLATE}" "${UPDATER_TIMER_TEMPLATE}" "${DEPLOY_SCRIPT}" "${ENV_EXAMPLE}"

echo "==> Oracle 4: Input, host, repo-dot, toggle, and token validation gates"
assert_exit() {
  local expected="$1"
  local label="$2"
  shift 2
  set +e
  "$@" >/dev/null 2>&1
  local rc=$?
  set -e
  if [[ "${rc}" -ne "${expected}" ]]; then
    echo "FAIL [${label}]: expected exit ${expected}, got ${rc}" >&2
    exit 1
  fi
}

assert_exit 1 "placeholder repo" env GITHUB_REPO="<GITHUB_OWNER>/<GITHUB_REPO>" bash "${DEPLOY_SCRIPT}"
assert_exit 1 "dotdot repo" env GITHUB_REPO="../.." bash "${DEPLOY_SCRIPT}"
assert_exit 1 "traversal tag" env GITHUB_REPO="octocat/mission-control" bash "${DEPLOY_SCRIPT}" "../escape"
assert_exit 1 "shell-inject tag" env GITHUB_REPO="octocat/mission-control" bash "${DEPLOY_SCRIPT}" "v1.0.0;id"
assert_exit 1 "oversized tag" env GITHUB_REPO="octocat/mission-control" bash "${DEPLOY_SCRIPT}" "v1.0.0-$(printf 'a%.0s' {1..70})"
assert_exit 1 "health host SSRF" env GITHUB_REPO="octocat/mission-control" HEALTH_HOST="127.0.0.1/ok#" bash "${DEPLOY_SCRIPT}"
assert_exit 1 "invalid FORCE_DEPLOY" env GITHUB_REPO="octocat/mission-control" FORCE_DEPLOY="yes" bash "${DEPLOY_SCRIPT}"
assert_exit 1 "invalid AUTO_ROLLBACK" env GITHUB_REPO="octocat/mission-control" AUTO_ROLLBACK="2" bash "${DEPLOY_SCRIPT}"

echo "==> Oracles 5–10 & Red-Team Negative Cases: Mock GitHub API, idempotency, flock, auto-rollback & quarantine"
SANDBOX="$(mktemp -d)"
SERVER_PID=""
cleanup_sandbox() {
  if [[ -n "${SERVER_PID}" ]]; then
    kill "${SERVER_PID}" 2>/dev/null || true
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
  rm -rf "${SANDBOX}"
}
trap cleanup_sandbox EXIT

PORTS_FILE="${SANDBOX}/ports.json"
STATE_FILE="${SANDBOX}/state.json"
OPT_DIR="${SANDBOX}/opt/mission-control"
mkdir -p "${OPT_DIR}"

python3 - "${PORTS_FILE}" "${STATE_FILE}" "${OPT_DIR}/app" <<'PY' &
import hashlib, http.server, json, os, socketserver, sys, threading

ports_file, state_file, live_app_path = sys.argv[1], sys.argv[2], sys.argv[3]

good_bin = b"#!/bin/sh\necho mission-control-v0.1.0\n"
good_sha = hashlib.sha256(good_bin).hexdigest()
bad_bin = b"#!/bin/sh\necho tampered-binary\n"
v2_broken_bin = b"#!/bin/sh\necho mission-control-v0.2.0-broken\n"
v2_broken_sha = hashlib.sha256(v2_broken_bin).hexdigest()
v2_fixed_bin = b"#!/bin/sh\necho mission-control-v0.2.1-fixed\n"
v2_fixed_sha = hashlib.sha256(v2_fixed_bin).hexdigest()

state = {
    "mode": "good",
    "api_auth_seen": False,
    "s3_auth_leaked": False,
    "health_calls": 0,
    "bin_downloads": 0,
}
lock = threading.Lock()

def persist_state():
    tmp = state_file + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(state, f)
    os.replace(tmp, state_file)

class S3Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        with lock:
            if self.headers.get("Authorization") is not None:
                state["s3_auth_leaked"] = True
                persist_state()
            mode = state["mode"]
            if self.path == "/blob/bin":
                state["bin_downloads"] += 1
                persist_state()

        if mode == "chunked_overflow" and self.path == "/blob/sha":
            self.send_response(200)
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            chunk = b"A" * 512
            self.wfile.write(f"{len(chunk):x}\r\n".encode("ascii") + chunk + b"\r\n0\r\n\r\n")
            return

        if self.path == "/blob/bin":
            if mode == "bad_sha":
                body = bad_bin
            elif mode == "v2_health_fail":
                body = v2_broken_bin
            elif mode == "v2_fixed":
                body = v2_fixed_bin
            else:
                body = good_bin
        elif self.path == "/blob/sha":
            if mode == "bad_sha_path":
                body = f"{good_sha}  /etc/passwd\n".encode("utf-8")
            elif mode == "crlf_sha":
                body = f"{good_sha}  mission-control-linux-x86_64\r\n".encode("utf-8")
            elif mode == "v2_health_fail":
                body = f"{v2_broken_sha}  mission-control-linux-x86_64\n".encode("utf-8")
            elif mode == "v2_fixed":
                body = f"{v2_fixed_sha}  mission-control-linux-x86_64\n".encode("utf-8")
            else:
                body = f"{good_sha}  mission-control-linux-x86_64\n".encode("utf-8")
        else:
            self.send_response(404)
            self.end_headers()
            return

        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

s3_server = socketserver.TCPServer(("127.0.0.1", 0), S3Handler)
s3_port = s3_server.server_address[1]

class ApiHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_POST(self):
        if self.path.startswith("/__set_mode/"):
            new_mode = self.path.split("/")[-1]
            with lock:
                state["mode"] = new_mode
                state["health_calls"] = 0
                state["bin_downloads"] = 0
                state["s3_auth_leaked"] = False
                persist_state()
            self.send_response(204)
            self.end_headers()
            return
        self.send_response(404)
        self.end_headers()

    def do_GET(self):
        if self.path == "/health":
            with lock:
                state["health_calls"] += 1
                calls = state["health_calls"]
                mode = state["mode"]
                persist_state()
            live_content = b""
            if os.path.isfile(live_app_path):
                live_content = open(live_app_path, "rb").read()
            if mode == "health_fail":
                unhealthy = True
            elif mode == "v2_health_fail":
                # Broken v0.2.0 fails health; once auto-rolled back to v0.1.0, health succeeds!
                unhealthy = b"v0.2.0-broken" in live_content
            elif mode == "good" and calls == 1:
                unhealthy = True
            else:
                unhealthy = False

            if unhealthy:
                body = b'{"status":"starting"}'
                self.send_response(503)
            else:
                body = b'{"status": "ok", "protocol_version": 1}'
                self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return

        auth = self.headers.get("Authorization", "")
        with lock:
            if auth == "Bearer test_mock_token_12345":
                state["api_auth_seen"] = True
                persist_state()
            mode = state["mode"]

        if self.path in ("/repos/octocat/mission-control/releases/latest", "/repos/octocat/mission-control/releases/tags/v0.1.0"):
            api_port = api_server.server_address[1]
            if mode == "null_json":
                payload = b"null"
            elif mode == "dup_assets":
                payload = json.dumps({
                    "assets": [
                        {"name": "mission-control-linux-x86_64", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/101"},
                        {"name": "mission-control-linux-x86_64", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/103"},
                        {"name": "mission-control-linux-x86_64.sha256", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/102"},
                    ]
                }).encode("utf-8")
            elif mode == "cross_origin_asset":
                payload = json.dumps({
                    "assets": [
                        {"name": "mission-control-linux-x86_64", "url": f"http://127.0.0.1:{s3_port}/repos/octocat/mission-control/releases/assets/101"},
                        {"name": "mission-control-linux-x86_64.sha256", "url": f"http://127.0.0.1:{s3_port}/repos/octocat/mission-control/releases/assets/102"},
                    ]
                }).encode("utf-8")
            elif mode == "userinfo_ssrf":
                payload = json.dumps({
                    "assets": [
                        {"name": "mission-control-linux-x86_64", "url": f"http://127.0.0.1:{api_port}@127.0.0.1:{s3_port}/repos/octocat/mission-control/releases/assets/101"},
                        {"name": "mission-control-linux-x86_64.sha256", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/102"},
                    ]
                }).encode("utf-8")
            else:
                payload = json.dumps({
                    "tag_name": "v0.1.0",
                    "assets": [
                        {"name": "mission-control-linux-x86_64", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/101"},
                        {"name": "mission-control-linux-x86_64.sha256", "url": f"http://127.0.0.1:{api_port}/repos/octocat/mission-control/releases/assets/102"},
                    ],
                }).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
            return

        if self.path == "/repos/octocat/mission-control/releases/assets/101":
            target = "file:///etc/passwd" if mode == "file_redirect" else f"http://localhost:{s3_port}/blob/bin"
            self.send_response(302)
            self.send_header("Location", target)
            self.end_headers()
            return

        if self.path == "/repos/octocat/mission-control/releases/assets/102":
            self.send_response(302)
            self.send_header("Location", f"http://localhost:{s3_port}/blob/sha")
            self.end_headers()
            return

        self.send_response(404)
        self.end_headers()

api_server = socketserver.TCPServer(("127.0.0.1", 0), ApiHandler)
api_port = api_server.server_address[1]

persist_state()
ports_tmp = ports_file + ".tmp"
with open(ports_tmp, "w", encoding="utf-8") as f:
    json.dump({"api_port": api_port, "s3_port": s3_port}, f)
os.replace(ports_tmp, ports_file)

t_s3 = threading.Thread(target=s3_server.serve_forever, daemon=True)
t_s3.start()
api_server.serve_forever()
PY
SERVER_PID=$!

for _ in $(seq 1 30); do
  [[ -f "${PORTS_FILE}" ]] && break
  sleep 0.1
done
API_PORT="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["api_port"])' "${PORTS_FILE}")"

printf 'original-v0.0.1-binary\n' > "${OPT_DIR}/app"
chmod 0755 "${OPT_DIR}/app"

# Single-quoted APP_PORT + shell-injection decoy confirms safe non-executing .env parsing!
cat > "${OPT_DIR}/.env" <<EOF
# safe comment
APP_PORT='${API_PORT}'
DECOY=\$(touch ${SANDBOX}/pwned)
EOF

TOKEN_FILE="${SANDBOX}/gh-release.token"
printf 'test_mock_token_12345\n' > "${TOKEN_FILE}"
chmod 600 "${TOKEN_FILE}"

MOCK_SYSTEMCTL="${SANDBOX}/mock-systemctl"
RESTART_LOG="${SANDBOX}/systemctl.log"
: > "${RESTART_LOG}"
cat > "${MOCK_SYSTEMCTL}" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >> "${RESTART_LOG}"
EOF
chmod 0755 "${MOCK_SYSTEMCTL}"

run_deploy() {
  GITHUB_REPO="octocat/mission-control" \
  OPT_DIR="${OPT_DIR}" \
  TOKEN_FILE="${TOKEN_FILE}" \
  ENV_FILE="${OPT_DIR}/.env" \
  GITHUB_API_BASE="http://127.0.0.1:${API_PORT}" \
  SYSTEMCTL_BIN="${MOCK_SYSTEMCTL}" \
  USE_SUDO=0 \
  ALLOW_INSECURE_HTTP=1 \
  HEALTH_RETRY_DELAY_SEC=0 \
  bash "${DEPLOY_SCRIPT}" "$@"
}

# Negative: multi-line token & world-readable token rejected before any network call
BAD_TOKEN="${SANDBOX}/bad.token"
printf 'line1\nline2\n' > "${BAD_TOKEN}"
chmod 600 "${BAD_TOKEN}"
assert_exit 1 "multi-line token" env TOKEN_FILE="${BAD_TOKEN}" GITHUB_REPO="octocat/mission-control" OPT_DIR="${OPT_DIR}" ENV_FILE="${OPT_DIR}/.env" GITHUB_API_BASE="http://127.0.0.1:${API_PORT}" ALLOW_INSECURE_HTTP=1 bash "${DEPLOY_SCRIPT}"

printf 'valid_token\n' > "${BAD_TOKEN}"
chmod 644 "${BAD_TOKEN}"
assert_exit 1 "world-readable token" env TOKEN_FILE="${BAD_TOKEN}" GITHUB_REPO="octocat/mission-control" OPT_DIR="${OPT_DIR}" ENV_FILE="${OPT_DIR}/.env" GITHUB_API_BASE="http://127.0.0.1:${API_PORT}" ALLOW_INSECURE_HTTP=1 bash "${DEPLOY_SCRIPT}"

# Negative: invalid APP_PORT fails BEFORE swap (exit 1, app untouched)
assert_exit 1 "bad APP_PORT before swap" env APP_PORT="notaport" GITHUB_REPO="octocat/mission-control" OPT_DIR="${OPT_DIR}" ENV_FILE="${OPT_DIR}/.env" GITHUB_API_BASE="http://127.0.0.1:${API_PORT}" ALLOW_INSECURE_HTTP=1 bash "${DEPLOY_SCRIPT}"
[[ "$(cat "${OPT_DIR}/app")" == "original-v0.0.1-binary" ]]

# Negative: cross-origin asset URL & userinfo SSRF rejected with ZERO token leak to S3
for bad_mode in cross_origin_asset userinfo_ssrf null_json dup_assets file_redirect chunked_overflow; do
  curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/${bad_mode}"
  assert_exit 1 "mode ${bad_mode}" run_deploy v0.1.0
  [[ "$(cat "${OPT_DIR}/app")" == "original-v0.0.1-binary" ]]
  python3 -c 'import json,sys; st=json.load(open(sys.argv[1])); assert st["s3_auth_leaked"] is False, st' "${STATE_FILE}"
done

# Oracle 5: Bad SHA256, malicious path .sha256, and CRLF .sha256 all abort with exit 2 and preserve app
for sha_mode in bad_sha bad_sha_path crlf_sha; do
  curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/${sha_mode}"
  assert_exit 2 "mode ${sha_mode}" run_deploy v0.1.0
  [[ "$(cat "${OPT_DIR}/app")" == "original-v0.0.1-binary" ]]
done

# Oracle 6: Happy-path pull (API -> cross-host localhost S3 redirect, no auth leak, 503->200 retry, spaced JSON)
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/good"
run_deploy v0.1.0

[[ -x "${OPT_DIR}/app" ]]
grep -q "mission-control-v0.1.0" "${OPT_DIR}/app"
[[ "$(cat "${OPT_DIR}/app.prev")" == "original-v0.0.1-binary" ]]
grep -q "^restart mission-control$" "${RESTART_LOG}"
[[ ! -e "${SANDBOX}/pwned" ]]
[[ "$(find "${OPT_DIR}/tmp" -mindepth 1 | wc -l)" -eq 0 ]]

python3 -c '
import json, sys
st = json.load(open(sys.argv[1]))
assert st["api_auth_seen"] is True, f"expected Authorization header on GitHub API call: {st}"
assert st["s3_auth_leaked"] is False, f"Authorization header leaked to redirected S3 host: {st}"
assert st["health_calls"] == 2, f"expected 1 transient 503 + 1 healthy 200 retry: {st}"
assert st["bin_downloads"] == 1, f"expected 1 binary download: {st}"
' "${STATE_FILE}"

# Oracle 8a: Idempotent SHA-256 skip (re-running latest on identical SHA skips binary download & restart)
RESTARTS_BEFORE="$(wc -l < "${RESTART_LOG}")"
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/good"
skip_out="$(run_deploy latest)"
printf '%s\n' "${skip_out}" | grep -q "Already up to date"
[[ "$(wc -l < "${RESTART_LOG}")" -eq "${RESTARTS_BEFORE}" ]]
python3 -c 'import json,sys; st=json.load(open(sys.argv[1])); assert st["bin_downloads"] == 0, st' "${STATE_FILE}"

# Oracle 8b: FORCE_DEPLOY=1 + BIND_ADDR precedence in .env forces re-download & restart
cat > "${OPT_DIR}/.env" <<EOF
APP_PORT=1
BIND_ADDR="127.0.0.1:${API_PORT}"
EOF
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/good"
FORCE_DEPLOY=1 run_deploy latest
python3 -c 'import json,sys; st=json.load(open(sys.argv[1])); assert st["bin_downloads"] == 1, st' "${STATE_FILE}"

# Oracle 9: Non-blocking flock guard prevents overlapping timer/manual runs
if command -v flock >/dev/null 2>&1; then
  RESTARTS_BEFORE_LOCK="$(wc -l < "${RESTART_LOG}")"
  curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/good"
  (
    flock -x 9
    lock_out="$(FORCE_DEPLOY=1 run_deploy latest)"
    printf '%s\n' "${lock_out}" | grep -q "skipping overlapping run"
  ) 9>"${OPT_DIR}/deploy.lock"
  [[ "$(wc -l < "${RESTART_LOG}")" -eq "${RESTARTS_BEFORE_LOCK}" ]]
  python3 -c 'import json,sys; st=json.load(open(sys.argv[1])); assert st["bin_downloads"] == 0, st' "${STATE_FILE}"
fi

# Oracle 10: AUTO_ROLLBACK=1 restores previous healthy binary, quarantines bad SHA, skips next poll, recovers on fix
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/v2_health_fail"
set +e
rb_out="$(AUTO_ROLLBACK=1 run_deploy latest 2>&1)"
rc_rb=$?
set -e
[[ "${rc_rb}" -eq 3 ]] || { echo "FAIL: expected exit 3 after auto-rollback, got ${rc_rb}" >&2; exit 1; }
printf '%s\n' "${rb_out}" | grep -q "AUTO-ROLLBACK SUCCEEDED"
grep -q "mission-control-v0.1.0" "${OPT_DIR}/app"
[[ -f "${OPT_DIR}/.failed-release.sha256" ]]

# Next timer poll sees quarantined v0.2.0 SHA -> skips without downloading binary or restarting
RESTARTS_BEFORE_QUARANTINE="$(wc -l < "${RESTART_LOG}")"
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/v2_health_fail"
q_out="$(run_deploy latest 2>&1)"
printf '%s\n' "${q_out}" | grep -q "skipping quarantined release"
[[ "$(wc -l < "${RESTART_LOG}")" -eq "${RESTARTS_BEFORE_QUARANTINE}" ]]
python3 -c 'import json,sys; st=json.load(open(sys.argv[1])); assert st["bin_downloads"] == 0, st' "${STATE_FILE}"

# Publishing fixed v0.2.1 deploys cleanly and clears .failed-release.sha256
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/v2_fixed"
run_deploy latest
grep -q "mission-control-v0.2.1-fixed" "${OPT_DIR}/app"
[[ ! -e "${OPT_DIR}/.failed-release.sha256" ]]

# Oracle 7a: AUTO_ROLLBACK=0 healthcheck exhaustion exits 3 and prints manual rollback command
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/health_fail"
set +e
fail_out="$(AUTO_ROLLBACK=0 FORCE_DEPLOY=1 run_deploy latest 2>&1)"
rc_health=$?
set -e
[[ "${rc_health}" -eq 3 ]] || { echo "FAIL: expected exit 3 on healthcheck failure, got ${rc_health}" >&2; exit 1; }
printf '%s\n' "${fail_out}" | grep -q "mv -f ${OPT_DIR}/app.prev ${OPT_DIR}/app"

# Oracle 7b: AUTO_ROLLBACK=0 failed systemctl restart exits 3 and prints manual rollback command
FAIL_SYSTEMCTL="${SANDBOX}/fail-systemctl"
printf '#!/usr/bin/env bash\nexit 1\n' > "${FAIL_SYSTEMCTL}"
chmod 0755 "${FAIL_SYSTEMCTL}"
curl -fsS -X POST "http://127.0.0.1:${API_PORT}/__set_mode/good"
set +e
restart_fail_out="$(
  GITHUB_REPO="octocat/mission-control" \
  OPT_DIR="${OPT_DIR}" \
  TOKEN_FILE="${TOKEN_FILE}" \
  ENV_FILE="${OPT_DIR}/.env" \
  GITHUB_API_BASE="http://127.0.0.1:${API_PORT}" \
  SYSTEMCTL_BIN="${FAIL_SYSTEMCTL}" \
  USE_SUDO=0 \
  ALLOW_INSECURE_HTTP=1 \
  AUTO_ROLLBACK=0 \
  FORCE_DEPLOY=1 \
  HEALTH_RETRY_DELAY_SEC=0 \
  bash "${DEPLOY_SCRIPT}" latest 2>&1
)"
rc_restart=$?
set -e
[[ "${rc_restart}" -eq 3 ]] || { echo "FAIL: expected exit 3 on restart failure, got ${rc_restart}" >&2; exit 1; }
printf '%s\n' "${restart_fail_out}" | grep -q "mv -f ${OPT_DIR}/app.prev ${OPT_DIR}/app"

echo "==> All Spec 06 & Spec 19 deploy acceptance & red-team oracles passed."
