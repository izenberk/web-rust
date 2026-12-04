---
slug: my-env
category: env
name: My Engineering Environment
tagline: Lean Linux VPS topology, Rust 2024 static release pipeline, and verifiable AI coding setup.
version: 2026.12
summary: Exact production server constraints, pull-only GitHub Releases deployment model, Cloudflare Tunnel ingress, and local Rust/TypeScript toolchain behind izenberk.com.
install_snippet: ./ops/scripts/deploy-pull.sh
sort_order: 40
---

## Production VPS Topology

- **Compute:** 2 vCPU, 4 GiB RAM, 60 GiB SSD Ubuntu Linux VPS
- **Public Ingress:** Outbound-only Cloudflare Tunnel (`cloudflared`) forwarding to `127.0.0.1:<APP_PORT>`; UFW allows SSH (`22/tcp`) only — zero exposed origin HTTP ports
- **Binary Artifact:** Single static `x86_64-unknown-linux-musl` binary built in GitHub Actions on semver tags (`v*`) with SHA-256 verification
- **Deployment Model:** Pull-only via `ops/scripts/deploy-pull.sh` (zero SSH keys in CI, atomic binary swap with `.prev` rollback backup, automated `/health` check)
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

# Cryptographic arlog bundle & deploy-pull acceptance tests
bash scripts/package-arlog-bundle.sh --verify
bash ops/scripts/test-deploy-pull.sh
```
