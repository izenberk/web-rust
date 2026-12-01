# Deployment Specification: Rust Web App (Pull Model via GitHub Releases)

## 1. Architecture Overview
- **Target Runtime:** Ubuntu Linux VPS (4 GB RAM / 60 GB Disk), non-root user (`<VPS_USER>`).
- **Build & Artifact:** GitHub Actions compiles a static Linux binary (`x86_64-unknown-linux-musl`) + SHA256 checksum and publishes them to **GitHub Releases** on version tags (`v*`).
- **Deployment (Pull-Only):** The VPS pulls the latest release binary over HTTPS (outbound-only). **GitHub Actions MUST NOT hold any SSH keys or push access to the VPS.**
- **Process Management:** `systemd` running the native binary bound strictly to `127.0.0.1:<APP_PORT>`.
- **Public Ingress:** Cloudflare Tunnel (`cloudflared`) routing public traffic to `http://127.0.0.1:<APP_PORT>`. UFW remains restricted to SSH (`22/tcp`) only.

---

## 2. Security & Secret Hygiene Rules (STRICT FOR AI AGENT)
1. **Zero Hardcoded Secrets:** NEVER hardcode real IPs, domains, API keys, database URLs, Cloudflare Tunnel tokens, or GitHub PATs in any generated file. Always use `<PLACEHOLDER>` syntax.
2. **No SSH Keys in CI:** Do not generate SSH/SCP steps in GitHub Actions. Release publishing must use only the built-in `${{ secrets.GITHUB_TOKEN }}`.
3. **Secret Separation:**
   - **In Git (Safe):** `.github/workflows/release.yml`, `ops/systemd/<APP_NAME>.service.template`, `ops/scripts/deploy-pull.sh`, `.env.example`.
   - **On VPS Only (Human-managed, `chmod 600`):**
     - `/opt/<APP_NAME>/.env` (Application runtime secrets)
     - `/etc/<APP_NAME>/gh-release.token` (Only if repo is **Private**: Fine-grained GitHub PAT with `Contents: Read-only` scoped to this single repo. Not needed for Public repos.)
     - `cloudflared` service token (managed via `cloudflared service install` directly on VPS).
4. **Least Privilege `sudo`:** The pull script should only require `sudo` for `systemctl restart <APP_NAME>` (configured manually by human via `/etc/sudoers.d/`).

---

## 3. Required Deliverables (Files to Generate)

### A. `.github/workflows/release.yml`
- **Trigger:** Push tags matching `v*` (e.g., `v0.1.0`).
- **Permissions:** `contents: write` (for creating GitHub Releases).
- **Steps:**
  1. Checkout code (`actions/checkout@v4`).
  2. Setup Rust stable with target `x86_64-unknown-linux-musl` (`dtolnay/rust-toolchain@stable`).
  3. Cache cargo dependencies (`Swatinem/rust-cache@v2`).
  4. Build release binary: `cargo build --release --target x86_64-unknown-linux-musl`.
  5. Package or rename binary to `<APP_NAME>-linux-x86_64` and generate `<APP_NAME>-linux-x86_64.sha256`.
  6. Publish both files to GitHub Releases (`softprops/action-gh-release@v2`).
- **Note:** Verify `Cargo.toml` uses pure-Rust TLS (e.g., `rustls`) instead of dynamic `openssl` to avoid `musl` linker issues.

### B. `ops/systemd/<APP_NAME>.service.template`
- `Type=simple`, `User=<VPS_USER>`, `WorkingDirectory=/opt/<APP_NAME>`.
- `EnvironmentFile=/opt/<APP_NAME>/.env`.
- `ExecStart=/opt/<APP_NAME>/app`.
- `Restart=always`, `RestartSec=3`.
- Include systemd sandboxing:
  - `NoNewPrivileges=true`
  - `ProtectSystem=strict`
  - `ProtectHome=true`
  - `ReadWritePaths=/opt/<APP_NAME>`

### C. `ops/scripts/deploy-pull.sh`
A bash script (`set -euo pipefail`) executed on the VPS to pull and apply a release:
1. Accepts optional version tag argument (e.g., `./deploy-pull.sh v0.1.0`); defaults to `latest`.
2. Checks if `/etc/<APP_NAME>/gh-release.token` exists; if so, passes it via `Authorization: Bearer` header (supports both Public and Private repos cleanly without exposing tokens in `ps aux`—use `curl -K -` or `--header` from file/stdin safely).
3. Downloads `<APP_NAME>-linux-x86_64` and `.sha256` into `/opt/<APP_NAME>/tmp/`.
4. Verifies integrity with `sha256sum -c`. Abort immediately on mismatch.
5. **Atomic Swap + Rollback Backup:**
   - Copy current `/opt/<APP_NAME>/app` (if exists) to `/opt/<APP_NAME>/app.prev`.
   - `chmod +x` new binary and `mv -f` to `/opt/<APP_NAME>/app`.
6. Restart service via `sudo /usr/bin/systemctl restart <APP_NAME>`.
7. Run a quick healthcheck against `http://127.0.0.1:<APP_PORT>/health` (retry 3 times). If failed, print error and instruct how to rollback (`mv -f app.prev app && sudo systemctl restart <APP_NAME>`).

### D. `.env.example`
- Document required environment variables (e.g., `APP_HOST=127.0.0.1`, `APP_PORT=3000`, `RUST_LOG=info`) with dummy values only.

---

## 4. Human-Only VPS Bootstrap Checklist (Do NOT automate in CI)
1. Create `/opt/<APP_NAME>` owned by `<VPS_USER>`.
2. Create `/opt/<APP_NAME>/.env` (`chmod 600`).
3. Install `ops/systemd/<APP_NAME>.service` to `/etc/systemd/system/` and run `systemctl daemon-reload && systemctl enable <APP_NAME>`.
4. Configure `/etc/sudoers.d/<APP_NAME>-deploy` using `visudo`:
   `<VPS_USER> ALL=(ALL) NOPASSWD: /usr/bin/systemctl restart <APP_NAME>`
5. Install `cloudflared` on VPS and route `<PUBLIC_DOMAIN>` -> `http://127.0.0.1:<APP_PORT>` via Cloudflare Zero Trust Dashboard.