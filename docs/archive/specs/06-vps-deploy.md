# Spec 06: VPS Pull-Model Release Packaging, Systemd Hardening & Deploy Script

## 1. Metadata & Ownership Mode
- **Target Paths:** `.github/workflows/release.yml`, `ops/systemd/mission-control.service.template`, `ops/scripts/deploy-pull.sh`, `ops/scripts/test-deploy-pull.sh`, `.env.example`, `scripts/quality-gates.sh`
- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (implement strictly from `LOCKED` spec)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (`LOCKED`) + [05-web-ui-mvp.md](05-web-ui-mvp.md) (`LOCKED`) + [DEPLOY_SPEC.md](../DEPLOY_SPEC.md) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies:** None (`Cargo.toml` and `web-ui/package.json` unchanged; deploy script uses standard Ubuntu VPS tools: `bash`, `curl`, `sha256sum`, `python3` stdlib).

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - **`.github/workflows/release.yml`:** Tag-triggered (`v*`) GitHub Actions workflow with `contents: write` ONLY (zero SSH keys, zero VPS push). Builds and tests `web-ui` first (so `rust-embed` bakes `web-ui/dist/` into the binary), runs Rust quality gates, builds static `x86_64-unknown-linux-musl` `server-control` binary, verifies static linkage, emits `mission-control-linux-x86_64` + basename-only `mission-control-linux-x86_64.sha256`, and publishes via `softprops/action-gh-release@v2` using `${{ secrets.GITHUB_TOKEN }}`.
  - **`ops/systemd/mission-control.service.template`:** Hardened `systemd` unit (`User=<VPS_USER>`, `WorkingDirectory=/opt/mission-control`, `EnvironmentFile=/opt/mission-control/.env`, `ExecStart=/opt/mission-control/app`, `Restart=always`, `RestartSec=3`) with full sandboxing (`NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome=true`, `ReadWritePaths=/opt/mission-control`, `PrivateTmp=true`, `ProtectKernelTunables=true`, `ProtectControlGroups=true`) and explicit cgroup caps (`MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64`, `LimitNOFILE=4096`) closing `01-phase1-mvp.md` §6's deferred resource limits.
  - **`ops/scripts/deploy-pull.sh`:** Pull-only VPS updater (`set -euo pipefail`) accepting optional tag (`latest` default), resolving assets through GitHub Releases API (supports both Public and Private repos), reading optional `/etc/<APP_NAME>/gh-release.token` strictly via `curl -K -` stdin (never in `ps aux` or forwarded on cross-origin S3 redirects), enforcing strict `.sha256` format + `sha256sum -c`, performing same-filesystem atomic swap + `app.prev` rollback backup, restarting via `sudo /usr/bin/systemctl restart <APP_NAME>`, and running 3-retry `/health` verification with rollback guidance on failure.
  - **`.env.example`:** Placeholder-free-of-secrets runtime env reference (`APP_HOST=127.0.0.1`, `APP_PORT=3000`, `TRUSTED_PROXIES`, thread caps, `RUST_LOG`).
  - **`ops/scripts/test-deploy-pull.sh` & `scripts/quality-gates.sh`:** Deterministic local mock-server harness + secret-hygiene + static template/workflow assertions integrated into `./scripts/quality-gates.sh`.
- **Explicit Non-Goals (Deferred):**
  - Automated VPS bootstrapping (`useradd`, `/etc/sudoers.d`, `cloudflared` tunnel provisioning, UFW rules) — human-only per `DEPLOY_SPEC.md` §4.
  - Dockerfiles, multi-arch (`aarch64`) cross-compilation, or automated rollback daemon.
  - Phase 2/3 labs (`lab-sympathy`, `lab-storage`, `lab-consensus`).

## 3. Public Contracts & Constants

### Hard Upper Bounds (`ops/scripts/deploy-pull.sh`)
```bash
APP_NAME="${APP_NAME:-mission-control}"           # regex: ^[a-z0-9][a-z0-9_-]{0,31}$
GITHUB_REPO="${GITHUB_REPO:-<GITHUB_OWNER>/<GITHUB_REPO>}" # regex: ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$
MAX_TAG_BYTES=64                                  # regex: ^latest$|^v[0-9]+\.[0-9]+\.[0-9]+([-.][A-Za-z0-9.]+)?$
MAX_METADATA_BYTES=1048576                        # 1 MiB GitHub Release JSON cap
MAX_BINARY_BYTES=104857600                        # 100 MiB release binary cap
MAX_SHA256_BYTES=256                              # Single-line sha256 file cap
MAX_TOKEN_BYTES=512                               # Optional PAT file cap
CURL_CONNECT_TIMEOUT_SEC=10
CURL_MAX_TIME_SEC=120
HEALTH_RETRIES=3
HEALTH_RETRY_DELAY_SEC=2
HEALTH_TIMEOUT_SEC=5
DEFAULT_APP_PORT=3000                             # Matches .env.example; parsed safely from .env if present
```

### Exit Codes (`ops/scripts/deploy-pull.sh`)
- `0` — Download verified, atomic swap completed, service restarted, `/health` returned HTTP `200` with `"status":"ok"`.
- `1` — Invalid arguments/config/placeholder (`GITHUB_REPO`, `APP_NAME`, tag, token format) or network/API download failure (live `app` untouched).
- `2` — Checksum format or `sha256sum -c` integrity mismatch (live `app` untouched).
- `3` — Service restarted but `/health` failed all `3` retries (prints exact `app.prev` rollback command).

## 4. Data Layout / Execution Mechanics
- **Release Pipeline (`.github/workflows/release.yml`):**
  1. `web-ui`: `npm --prefix web-ui ci` → `typecheck` → `test` → `build` (populates `web-ui/dist/`).
  2. Rust gates: `cargo fmt --all -- --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace`.
  3. Static musl build: `cargo build --release --locked --target x86_64-unknown-linux-musl --bin server-control` → verify static ELF via `file` → copy to `dist-release/mission-control-linux-x86_64` → generate basename-only `mission-control-linux-x86_64.sha256` → publish both to GitHub Release.
- **VPS Pull State Machine (`ops/scripts/deploy-pull.sh`):**
  1. `Validate`: check `APP_NAME`, `GITHUB_REPO` (rejects `<PLACEHOLDER>`), and tag regex (`$1` or `latest`); enforce `umask 077`; create isolated temp dir under `${OPT_DIR}/tmp/release.XXXXXX` with `EXIT` cleanup trap.
  2. `Auth`: if `${TOKEN_FILE}` exists, validate non-empty, `<= 512 B`, single line with no control chars/quotes, and pass `Authorization: Bearer <token>` strictly over `curl -K -` stdin (no token in argv/`ps aux`; curl default strips `Authorization` on cross-host redirects to S3).
  3. `Resolve & Fetch`: `GET ${GITHUB_API_BASE}/repos/${GITHUB_REPO}/releases/{latest|tags/<tag>}` (`--max-filesize 1048576`) → parse exact `url` for `${APP_NAME}-linux-x86_64` and `${APP_NAME}-linux-x86_64.sha256` via `python3` stdlib JSON (zero `jq` dep) → download both with `Accept: application/octet-stream` and respective `--max-filesize` caps.
  4. `Verify`: confirm `.sha256` matches `^[0-9a-fA-F]{64}  <BIN_ASSET>$` (single line, exact basename) → execute `(cd "${WORK_DIR}" && sha256sum -c "${SHA_ASSET}")`. On failure, abort with exit `2`.
  5. `Swap & Restart`: if `${OPT_DIR}/app` exists, `cp -pf "${OPT_DIR}/app" "${OPT_DIR}/app.prev"`; `chmod 0755 "${WORK_DIR}/${BIN_ASSET}"` and atomic `mv -f "${WORK_DIR}/${BIN_ASSET}" "${OPT_DIR}/app"`; run `sudo /usr/bin/systemctl restart "${APP_NAME}"` (or mock binary when `USE_SUDO=0` in tests).
  6. `Healthcheck`: parse `APP_PORT` from `${ENV_FILE}` via strict regex (never `source` `.env`), default `3000`; poll `http://${HEALTH_HOST}:${APP_PORT}/health` up to `3` times (`2s` delay); require HTTP `200` + `"status":"ok"`. On exhaustion, print exact rollback command and exit `3`.

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Tag injection (`../foo`, `v1;rm -rf /`, `> 64 B`) | Strict tag regex & byte length check | Reject immediately with exit `1` | `0` network calls |
| Unreplaced `<GITHUB_OWNER>/<GITHUB_REPO>` | `GITHUB_REPO` regex check | Reject immediately with exit `1` | `0` network calls |
| Token exposure via `ps aux` or S3 redirect | `curl -K -` stdin + no `--location-trusted` | Token never in argv or sent to redirect host | Zero token leak |
| Corrupted / tampered release binary | `sha256sum -c` mismatch | Abort with exit `2`; live `app` untouched | `<= 100 MiB` temp cleaned |
| Malicious `.sha256` referencing `/etc/passwd` | Exact single-line basename regex pre-check | Abort with exit `2` before `sha256sum -c` | `<= 256 B` read |
| Oversized API JSON or binary response | `curl --max-filesize` (`1 MiB` / `100 MiB`) | Abort transfer with exit `1`; trap deletes temp | Bounded disk in `tmp/` |
| Shell injection in `/opt/<app>/.env` | Regex extraction of `APP_PORT` (no `source`) | Never executes `.env` lines as shell code | `0` code execution |
| New binary fails startup / `/health` | 3-retry `/health` probe (`200` + `"status":"ok"`) | Exit `3` and print exact `app.prev` rollback cmd | `app.prev` preserved |
| Hardcoded secret / SSH step in git | Secret-hygiene gate in `test-deploy-pull.sh` | Fail quality gates immediately | Zero secrets committed |
| Workload/memory spike on live VPS | `systemd` `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64` | Kernel cgroup contains process; SSH/tunnel survive | Bounded VPS envelope |

## 6. Falsifiable Acceptance Oracles
1. **Shell Syntax & Workflow Integrity:** `bash -n ops/scripts/deploy-pull.sh` and `bash -n ops/scripts/test-deploy-pull.sh` exit `0`; `.github/workflows/release.yml` parses cleanly, contains `contents: write`, `npm --prefix web-ui run build` prior to `x86_64-unknown-linux-musl` build, `softprops/action-gh-release@v2`, and **zero** SSH/SCP steps.
2. **Systemd Sandboxing & Cgroup Caps:** `ops/systemd/mission-control.service.template` contains `<VPS_USER>`, `NoNewPrivileges=true`, `ProtectSystem=strict`, `ProtectHome=true`, `ReadWritePaths=/opt/mission-control`, `MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64`, and `ExecStart=/opt/mission-control/app`.
3. **Zero-Secret Hygiene Scan:** Automated scan across `.github/workflows/release.yml`, `ops/systemd/*`, `ops/scripts/deploy-pull.sh`, and `.env.example` confirms zero GitHub PAT prefixes (`ghp_`, `github_pat_`), zero private key blocks (`BEGIN .* PRIVATE KEY`), zero SSH commands, and zero non-loopback hardcoded IPv4 addresses.
4. **Input Validation Gate:** `deploy-pull.sh` rejects unreplaced `GITHUB_REPO="<GITHUB_OWNER>/<GITHUB_REPO>"`, invalid tags (`../bad`, `v1;id`, `v1.0.0$(id)`), and oversized tags with exit `1` before any HTTP call.
5. **SHA256 Tamper & Path-Injection Rejection:** Against the local mock GitHub API, (a) a binary whose bytes do not match `.sha256` and (b) a `.sha256` referencing a different filename both abort with exit `2` and leave pre-existing `app` byte-identical.
6. **Happy-Path Pull, Auth-Header Non-Leakage & Atomic Swap:** Against the local mock server (with `TOKEN_FILE` present and asset download redirecting to a second port simulating S3), `deploy-pull.sh v0.1.0` sends `Authorization: Bearer` to the API endpoint, does **not** forward `Authorization` to the redirected asset port, backs up prior `app` to `app.prev`, swaps executable `app`, invokes mock `systemctl restart`, retries transient `503` then passes `200 {"status":"ok"}`, and cleans up its temp directory (`exit 0`).
7. **Healthcheck Failure Rollback Oracle:** When mock `/health` returns `503` on all 3 attempts, `deploy-pull.sh` exits `3`, preserves `app.prev`, and prints the exact rollback command referencing `app.prev`.
8. **Full Quality Gate Integration:** `./scripts/quality-gates.sh` executes `ops/scripts/test-deploy-pull.sh` alongside `web-ui` and Rust workspace gates and exits `0`.
