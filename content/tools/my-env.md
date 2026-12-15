---
slug: my-env
category: env
name: My Engineering Environment
tagline: Lean Linux VPS topology, Rust 2024 static release pipeline, and automated Zero-SSH Pull-Only CI/CD.
version: 2026.12
summary: Exact production server constraints, automated Pull-Only GitHub Releases deployment via systemd timer, Cloudflare Tunnel ingress, and local Rust/TypeScript toolchain behind izenberk.com.
install_snippet: systemctl list-timers mission-control-updater.timer
sort_order: 40
---

## Production VPS Topology

- **Compute:** 2 vCPU, 4 GiB RAM, 60 GiB SSD Ubuntu Linux VPS
- **Public Ingress:** Outbound-only Cloudflare Tunnel (`cloudflared`) forwarding to `127.0.0.1:<APP_PORT>`; UFW allows SSH (`22/tcp`) only — zero exposed origin HTTP ports
- **CI & Binary Artifact:** Read-only `ci.yml` on `main`/PRs plus static `x86_64-unknown-linux-musl` binary built by `release.yml` on semver tags (`v*`) or `workflow_dispatch` with SHA-256 verification and live smoke tests
- **Automated Deployment Model:** Pull-Only via `mission-control-updater.timer` (polls every `3 min` + `30 s` jitter) invoking `ops/scripts/deploy-pull.sh` — zero SSH keys in CI, `flock` concurrency lock, idempotent SHA-256 skip, atomic binary swap with `.prev` backup, `AUTO_ROLLBACK=1`, and failed-SHA quarantine
- **Persistent State:** Atomic plain-text Markdown articles stored under `/opt/mission-control/data/articles/*.md`, surviving binary upgrades untouched

## Local Toolchain & Quality Gates

Every change passes `./scripts/quality-gates.sh` and `arlog_run_proof` before release:

```bash
# Rust workspace (edition 2024, zero-panic production lints)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Zero-runtime-dependency TypeScript /lab bundle
npm --prefix web-ui run typecheck
npm --prefix web-ui run test
npm --prefix web-ui run build

# Global Agent Skills v2.3.2 bundle & Pull-Only CI/CD acceptance tests
bash scripts/package-arlog-bundle.sh --verify
bash ops/scripts/test-deploy-pull.sh
```
