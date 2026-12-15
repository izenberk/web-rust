# Deployment Specification: Rust Web App (Automated Pull-Only CI/CD via GitHub Releases)

## 1. Architecture Overview
- **Target Runtime:** Ubuntu Linux VPS (2 vCPU / 4 GB RAM / 60 GB Disk), non-root user (`<VPS_USER>`).
- **CI Quality Gates (`.github/workflows/ci.yml`):** Runs strictly read-only (`contents: read`) on every `push` and `pull_request` to `main`, executing bundle verification, `web-ui` checks/build, Rust `fmt`/`clippy`/`test`, and `ops/scripts/test-deploy-pull.sh`.
- **Build & Release (`.github/workflows/release.yml`):** Compiles a static Linux binary (`x86_64-unknown-linux-musl`) + SHA256 checksum, runs an isolated smoke test, and publishes both assets to **GitHub Releases** on semver tags (`v*`) or manual `workflow_dispatch` with an explicit tag input.
- **Automated Deployment (Pull-Only via `systemd` Timer):** A `systemd` timer (`mission-control-updater.timer`) polls GitHub Releases every 3 minutes (`+30s` jitter) outbound-only over HTTPS via `ops/scripts/deploy-pull.sh`. **GitHub Actions MUST NOT hold any SSH keys or push access to the VPS.**
- **Process Management:** `systemd` running the native binary bound strictly to `127.0.0.1:<APP_PORT>`.
- **Public Ingress:** Cloudflare Tunnel (`cloudflared`) routing public traffic to `http://127.0.0.1:<APP_PORT>`. UFW remains restricted to SSH (`22/tcp`) only.

---

## 2. Security & Secret Hygiene Rules (STRICT FOR AI AGENT)
1. **Zero Hardcoded Secrets:** NEVER hardcode real IPs, domains, API keys, database URLs, Cloudflare Tunnel tokens, or GitHub PATs in any generated file. Always use `<PLACEHOLDER>` syntax.
2. **No SSH Keys in CI:** Do not generate SSH/SCP steps in GitHub Actions. Release publishing must use only the built-in `${{ secrets.GITHUB_TOKEN }}`.
3. **Secret Separation:**
   - **In Git (Safe):** `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `ops/systemd/<APP_NAME>.service.template`, `ops/systemd/<APP_NAME>-updater.service.template`, `ops/systemd/<APP_NAME>-updater.timer.template`, `ops/scripts/deploy-pull.sh`, `.env.example`.
   - **On VPS Only (Human-managed, `chmod 600`):**
     - `/opt/<APP_NAME>/.env` (Application runtime secrets)
     - `/etc/<APP_NAME>/gh-release.token` (Only if repo is **Private** — or optional read-only PAT for higher GitHub API rate limits on Public repos: Fine-grained GitHub PAT with `Contents: Read-only` scoped to this single repo.)
     - `cloudflared` service token (managed via `cloudflared service install` directly on VPS).
4. **Least Privilege `sudo`:** The pull script only requires `sudo` for `systemctl restart <APP_NAME>` (configured manually by human via `/etc/sudoers.d/`).

---

## 3. Required Deliverables

### A. `.github/workflows/ci.yml`
- **Trigger:** `push` and `pull_request` on `main`.
- **Permissions:** `contents: read` (strictly read-only; `persist-credentials: false`).
- **Steps:** Global Agent Skills bundle verify, `web-ui` (`npm ci`, `typecheck`, `test`, `build`), Rust (`fmt`, `clippy -D warnings`, `test --locked`), and `bash ops/scripts/test-deploy-pull.sh`.

### B. `.github/workflows/release.yml`
- **Trigger:** Push tags matching `v*` (e.g., `v0.2.9`) or manual `workflow_dispatch` with an explicit validated `tag` input.
- **Job Split:** `build` (`contents: read`) verifies everything, builds `x86_64-unknown-linux-musl`, smoke-tests `/health`, `/`, `/lab`, `/articles`, `/tools/arlog`, `/tools/agent-skills`, `/about`, `/downloads/manifest.json`, and `/admin` (`404`); `publish` (`contents: write`) re-verifies SHA-256 and publishes to GitHub Releases (`softprops/action-gh-release@v2`).

### C. `ops/systemd/mission-control.service.template`
- `Type=simple`, `User=<VPS_USER>`, `WorkingDirectory=/opt/mission-control`, `EnvironmentFile=/opt/mission-control/.env`, `ExecStart=/opt/mission-control/app`, `Restart=always`, `RestartSec=3`.
- Full systemd sandboxing (`NoNewPrivileges=true`, `ProtectSystem=strict`, `ProtectHome=true`, `PrivateTmp=true`, `RestrictSUIDSGID=true`, `ReadWritePaths=/opt/mission-control`) and cgroup limits (`MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64`).

### D. `ops/systemd/mission-control-updater.{service,timer}.template`
- **Service (`Type=oneshot`):** Runs `/opt/mission-control/deploy-pull.sh latest` as `<VPS_USER>` with `GITHUB_REPO=<GITHUB_OWNER>/<GITHUB_REPO>` and `AUTO_ROLLBACK=1`, bounded by `TimeoutStartSec=180`, `MemoryMax=256M`, `CPUQuota=50%`, `TasksMax=32`. (`NoNewPrivileges` is omitted strictly on the updater oneshot so least-privilege `sudo -n /usr/bin/systemctl restart mission-control` works.)
- **Timer:** `OnBootSec=2min`, `OnUnitActiveSec=3min`, `RandomizedDelaySec=30s`, `Persistent=true` (~20 lightweight metadata+checksum checks/hr — well under GitHub's 60 req/hr unauthenticated API limit, and 5,000 req/hr with a read-only token).

### E. `ops/scripts/deploy-pull.sh`
A hardened bash script (`set -euo pipefail`, `umask 077`) safe for unattended `systemd` timer polling:
1. Accepts optional version tag argument (`./deploy-pull.sh v0.2.9`); defaults to `latest`.
2. Acquires a non-blocking exclusive `flock` lock (`/opt/mission-control/deploy.lock`) so overlapping timer ticks or manual runs never race.
3. Fetches release metadata and the `<= 256 B` `.sha256` file first (validating strict single-line LF + filename format).
4. **Idempotent Skip & Quarantine Check (before downloading binary):**
   - Skips immediately (`exit 0`, zero binary download, zero restart) if the live `/opt/mission-control/app` SHA-256 already matches the remote `.sha256` (override with `FORCE_DEPLOY=1`).
   - Skips immediately (`exit 0` with warning) if the remote SHA-256 matches `/opt/mission-control/.failed-release.sha256` from a prior failed healthcheck, preventing crash-loops until a newer release is published (or `FORCE_DEPLOY=1` is set).
5. Downloads `mission-control-linux-x86_64`, verifies SHA-256 strictly, backs up `app` → `app.prev`, swaps atomically, restarts `mission-control`, and checks `http://127.0.0.1:<APP_PORT>/health` (3 retries).
6. **Automatic Rollback (`AUTO_ROLLBACK=1` default):** If restart or healthcheck fails after swap, records the broken SHA-256 in `.failed-release.sha256`, restores `app.prev` → `app`, restarts the service, runs a rollback healthcheck, and exits `3` so `journalctl` / `systemd` alerts the operator while keeping the site online. Successful deploys clear `.failed-release.sha256`.

---

## 4. Human-Only VPS Bootstrap Checklist (One-Time Setup)
1. Create `/opt/mission-control` owned by `<VPS_USER>` and copy `ops/scripts/deploy-pull.sh` to `/opt/mission-control/deploy-pull.sh` (`chmod 0755`).
2. Create `/opt/mission-control/.env` (`chmod 600`).
3. Install `ops/systemd/mission-control.service.template` to `/etc/systemd/system/mission-control.service` (replacing `<VPS_USER>`).
4. Configure `/etc/sudoers.d/mission-control-deploy` using `visudo`:
   `<VPS_USER> ALL=(ALL) NOPASSWD: /usr/bin/systemctl restart mission-control`
5. Enable automated Pull-Only updates by installing both updater templates (replacing `<VPS_USER>` and `<GITHUB_OWNER>/<GITHUB_REPO>`):
   ```bash
   sudo cp ops/systemd/mission-control-updater.service.template /etc/systemd/system/mission-control-updater.service
   sudo cp ops/systemd/mission-control-updater.timer.template /etc/systemd/system/mission-control-updater.timer
   sudo sed -i 's/<VPS_USER>/your_vps_user/g; s|<GITHUB_OWNER>/<GITHUB_REPO>|izenberk/web-rust|g' /etc/systemd/system/mission-control-updater.service
   sudo systemctl daemon-reload
   sudo systemctl enable --now mission-control.service
   sudo systemctl enable --now mission-control-updater.timer
   ```
6. Verify the timer and logs on the VPS:
   ```bash
   systemctl list-timers mission-control-updater.timer
   sudo systemctl start mission-control-updater.service
   journalctl -u mission-control-updater.service -n 50 --no-pager
   ```
7. Install `cloudflared` on VPS and route `<PUBLIC_DOMAIN>` -> `http://127.0.0.1:<APP_PORT>` via Cloudflare Zero Trust Dashboard.
