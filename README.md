# Rust Systems Mission Control — Live Telemetry & Tail-Latency Load Arena

> **"The Website IS the Portfolio."**  
> An interactive, single-static-binary Rust systems engineering showcase streaming live process allocator telemetry at 100 ms cadence while running isolated, multiplayer-queued contention and zero-copy tail-latency benchmarks on a compact Linux VPS.

---

## Core Engineering Pillars

- **Dual-Runtime Control vs. Workload Isolation:** Two independent Tokio runtimes inside one process — `rt-control` (`<= 2` threads) serves HTTP/WS, the 100 ms Runtime HUD ticker, multiplayer queue, and live traces, while `rt-workload` (`1` worker + `1` blocking coordinator) executes heavy benchmarks with cooperative preemption and an independent 5 s watchdog.
- **Zero-GC Allocator & OS Telemetry:** Custom `#[global_allocator]` (`TrackingAllocator`) tracks exact heap bytes and allocation/deallocation rates with `Ordering::Relaxed` atomics alongside zero-allocation Linux `/proc/self/status` `VmRSS` polling (graceful `N/A` fallback on non-Linux hosts).
- **Tail Latency First (HDR Histogram):** Every Load Arena operation is recorded in pre-allocated HDR Histograms reporting monotonic `p50 <= p95 <= p99 <= p99.9 <= max` microseconds across both Rust and TypeScript wire contracts.
- **Zero-Copy & Contention Showdowns:**
  - *Contention:* `std::sync::Mutex` vs `std::sync::RwLock` vs Lock-Free Sharded Atomics (64-byte cache-line padded).
  - *Serialization:* `serde_json` (allocating) vs `rkyv` (`bytecheck`-validated zero-copy access).
- **Single Static Binary Deployment:** Zero-runtime-dependency Vanilla TypeScript + HiDPI `<canvas>` Mission Control SPA (~20 KiB gzipped) embedded directly into the static `x86_64-unknown-linux-musl` Rust binary via `rust-embed`, deployed pull-only via GitHub Releases, `systemd` cgroups, and Cloudflare Tunnel.

---

## Architecture

```text
+----------------------------------------------------------------------+
| Browser Mission Control UI (Zero-Dep TS + HiDPI Canvas, rust-embed)  |
|  [Always-On 10 Hz HUD] | [Overview & Load Arena] | [Live Trace Log]  |
+----------------------------------+-----------------------------------+
                                   | HTTP / WebSocket (v1 JSON, <=16 KiB)
                                   v
+----------------------------------------------------------------------+
| Tokio Runtime #1: rt-control (Axum, 100ms HUD, Rate Limiter & Queue) |
+------------------+--------------------------------+------------------+
                   | Lock-Free Atomic Reads         | Bounded mpsc(1)
                   v                                v
+----------------------------------+  +--------------------------------+
| TrackingAllocator + /proc/self   |  | Tokio Runtime #2: rt-workload  |
| - Exact Heap Bytes & ops/sec     |  | - Pre-allocated <=64 MiB Arena |
| - Zero-alloc Linux VmRSS reader  |  | - Contention & rkyv/JSON Labs  |
+----------------------------------+  +--------------------------------+
```

---

## Workspace Layout

| Path | Role |
| :--- | :--- |
| [`crates/protocol-schema`](crates/protocol-schema) | Versioned WS v1 contracts, fail-closed ingress/egress codecs, `rkyv` `bytecheck` benchmark payload, and `ts-rs` TypeScript parity oracle |
| [`crates/telemetry-alloc`](crates/telemetry-alloc) | Cache-line-padded `TrackingAllocator` (`GlobalAlloc`), lock-free rate/delta math, and zero-alloc Linux `/proc/self/status` `VmRSS` parser |
| [`crates/lab-loadtest`](crates/lab-loadtest) | Pre-allocated (`<= 64 MiB`) Load Arena, 5 benchmark modes, HDR Histogram tail-latency engine, and cooperative stop/timeout guardrails |
| [`crates/server-control`](crates/server-control) | Dual Tokio runtimes, trusted-proxy IP extraction (`CF-Connecting-IP` / `XFF` / `X-Real-IP`), fair multiplayer queue, slow-viewer cutoff, and `rust-embed` static UI router |
| [`web-ui`](web-ui) | Zero-runtime-dependency TypeScript SPA (Vite + Vitest), `O(1)` bounded ring buffers, HiDPI `<canvas>` sparklines & A/B latency charts, strict CSP (`script-src 'self'; style-src 'self'`) |
| [`ops`](ops) & [`.github/workflows/release.yml`](.github/workflows/release.yml) | Static `musl` release pipeline, hardened `systemd` unit template with cgroup caps, pull-only SHA256-verified VPS updater, and local mock-server test harness |
| [`docs`](docs/README.md) | Documentation index ([`docs/README.md`](docs/README.md)), architecture blueprint ([`BLUEPRINT.md`](docs/BLUEPRINT.md)), deployment runbook ([`DEPLOY_SPEC.md`](docs/DEPLOY_SPEC.md)), Thai lab guides (`docs/labs/`), active briefs & specs (`docs/briefs/`, `docs/specs/`), ADR ([`ADR-0001`](docs/adr/0001-web-ui-zero-runtime-deps.md)), and historical archive (`docs/archive/`) |

---

## Public Safety Guardrails (Hard Bounds)

| Guardrail | Hard Limit |
| :--- | :--- |
| Active heavy workload slots | `1` globally (prevents cross-run latency distortion) |
| Global waiting queue depth | `32` FIFO (immediate `QueueFull` rejection, never evicts) |
| Per-IP fairness & submission rate | `<= 1` active/queued job per IP; `1` job / `5 s` cooldown |
| Concurrent WebSocket viewers | `200` global (`503`), `5` per canonical IP (`429`) |
| Pre-allocated workload arena | `<= 64 MiB` fixed at startup (zero user-sized heap growth) |
| Hard benchmark execution timeout | `5,000 ms` cooperative watchdog (publishes `timeout_clamped` partial stats) |
| Client WS ingress frame cap | `16 KiB` pre-parse rejection; disconnect after `5` consecutive protocol errors |
| Slow/unresponsive viewer cutoff | Latest-wins frame dropping; disconnect after `10 s` sustained lag |
| `systemd` VPS cgroup caps | `MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64` |

---

## Local Development

### Prerequisites
- Rust stable toolchain (Edition 2024)
- Node.js 22+ & npm (for `web-ui`)
- `bash`, `curl`, `sha256sum`, `python3` (for deploy script tests)

### Run Locally
```bash
# 1. Install web-ui devDependencies and build embedded bundle
npm --prefix web-ui ci
npm --prefix web-ui run build

# 2. Run the Mission Control server (default: http://127.0.0.1:8080)
cargo run -p server-control
```

For hot-reloading frontend development alongside the Rust backend:
```bash
# Terminal 1: Rust backend on 127.0.0.1:8080
cargo run -p server-control

# Terminal 2: Vite dev server on http://127.0.0.1:5173 (proxies /ws, /health, /healthz)
npm --prefix web-ui run dev
```

### Quality Gates
Run the complete TypeScript, Rust, and Ops acceptance suite:
```bash
./scripts/quality-gates.sh
```
This enforces:
1. `web-ui`: `tsc --noEmit`, `vitest run` (codec, ring-buffer store, scale, WS client), and `vite build`
2. Rust: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (including `protocol-schema` `ts-rs` byte-for-byte binding parity)
3. Ops: `ops/scripts/test-deploy-pull.sh` (workflow YAML/secret hygiene, systemd checks, and mock GitHub Releases + S3 redirect + SHA256 tamper + `/health` rollback harness)

---

## Production Deployment (Pull-Only GitHub Releases)

The VPS pulls signed/checksummed static Linux binaries outbound-only — CI holds **zero** SSH keys or VPS credentials. See [`docs/DEPLOY_SPEC.md`](docs/DEPLOY_SPEC.md) and [`docs/specs/19-automated-pull-cicd.md`](docs/specs/19-automated-pull-cicd.md) for the full bootstrap checklist.

1. **Publish a release tag:**
   ```bash
   git tag v0.1.0 && git push origin v0.1.0
   ```
   GitHub Actions builds `web-ui`, runs all quality gates, compiles a static `x86_64-unknown-linux-musl` binary, smoke-tests `/` and `/health`, and publishes `mission-control-linux-x86_64` + `.sha256` to GitHub Releases.
2. **Pull & apply atomically on the VPS:**
   ```bash
   GITHUB_REPO=<GITHUB_OWNER>/<GITHUB_REPO> /opt/mission-control/deploy-pull.sh v0.1.0
   ```
3. **Rollback to previous binary if needed:**
   ```bash
   mv -f /opt/mission-control/app.prev /opt/mission-control/app && sudo /usr/bin/systemctl restart mission-control
   ```

---

## Roadmap

- [x] **Phase 1 — Foundation & Load Arena MVP:** `protocol-schema`, `telemetry-alloc`, `lab-loadtest`, `server-control`, zero-dep `web-ui` Mission Control SPA, and static `musl` VPS pull-deploy pipeline.
- [ ] **Phase 2 — Hardware & Storage Internals:** Mechanical Sympathy Lab (`lab-sympathy`: False Sharing & AoS vs SoA) and Custom Binary WAL + CRC32/Bloom Hex Inspector (`lab-storage`).
- [ ] **Phase 3 — Distributed Systems:** 5-Node In-Memory Deterministic Raft Consensus & Chaos Simulator (`lab-consensus`).

---

## License

[MIT](Cargo.toml)
