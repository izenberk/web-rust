---
slug: mission-control
category: platform
name: Systems Mission Control & Lab Architecture
tagline: Dual-runtime Rust 2024 web server powering this editorial platform, the isolated /lab benchmark arena, and automated Pull-Only CI/CD.
version: 1.2.0
summary: Architecture, dual-runtime isolation boundaries, WebSocket protocol limits, embedded Global Agent Skills distribution, and Zero-SSH Pull-Only CI/CD specification for izenberk.com.
install_snippet: ./scripts/quality-gates.sh
sort_order: 30
---

## Dual-Runtime Process Isolation

`izenberk.com` runs as a single static `x86_64-unknown-linux-musl` binary containing two isolated Tokio runtimes:

- **`rt-control`:** Serves SSR HTML from a lock-free `ArcSwap` snapshot, compile-time embedded `SKILL.md` previews, `/downloads/*` Global Agent Skills bundles (`~24 KiB` total; `arlog` binaries install directly from GitHub Releases), `/health`/`/healthz`, and the `/ws` `10 Hz` telemetry hub (isolated exclusively to `/lab`).
- **`rt-workload`:** Executes CPU-intensive contention/serialization benchmarks (`lab-loadtest`) and Mechanical Sympathy cache-line/layout paired A/B showdowns (`lab-sympathy`, `32 MiB` pre-allocated arena) under a shared global `1`-active-job FIFO queue and `5 s` hard execution timeout, alongside a dedicated serialized Binary WAL I/O worker lane (`lab-storage`, IEEE CRC32 + `8,192`-bit Bloom filter + `2 MiB` rotating disk ring + isolated fault-replay simulator) and a dedicated auto-pausing 5-node deterministic Raft consensus lane (`lab-consensus`, discrete `10 ms` virtual clock + 3-vs-2 partition/rollback + isolated 64-bit seed replay).

## Fail-Closed Production Guardrails

| Surface | Hard Bound | Enforcement |
| :--- | :--- | :--- |
| **WebSocket Ingress (`/ws`)** | `200` global viewers, `5`/IP, `16 KiB` max frame | Per-IP connection map + frame guard + `10 s` slow-viewer cutoff |
| **Load Arena Queue** | `1` active job, bounded FIFO queue, `1 job / 5 s` per IP | Fair multiplayer scheduler + cooperative cancellation token |
| **Article Studio (`/admin/*`)** | `500` articles max, `256 KiB` Markdown cap, `300 KiB` form cap | Cloudflare Access + constant-time app token + HMAC CSRF (`404` when unconfigured) |
| **Systemd App Sandbox** | `MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64` | `ProtectSystem=strict`, `NoNewPrivileges=true`, `ReadWritePaths=/opt/mission-control` |
| **Systemd Pull Updater** | `MemoryMax=256M`, `CPUQuota=50%`, `TasksMax=32`, `TimeoutStartSec=180` | `ProtectSystem=strict`, `ProtectHome=true`, `PrivateTmp=true`, non-blocking `flock` |

## Automated Pull-Only CI/CD Pipeline (Zero SSH)

Production releases ship without storing any SSH keys or inbound deploy credentials in CI:

- **Continuous Integration (`.github/workflows/ci.yml`):** Strictly read-only (`contents: read`) on every `push` and `pull_request` to `main`, executing `package-arlog-bundle.sh --verify`, `web-ui` checks/build, Rust `fmt`/`clippy -D warnings`/`test --locked`, and `ops/scripts/test-deploy-pull.sh`.
- **Static Release Publishing (`.github/workflows/release.yml`):** Triggered by semver tags (`v*`) or manual `workflow_dispatch`, splits read-only `build` from `publish` (`contents: write`), smoke-tests the compiled `x86_64-unknown-linux-musl` binary from `/tmp`, and publishes binary + `.sha256` to GitHub Releases.
- **Unattended VPS Auto-Pull (`mission-control-updater.timer`):** Polls GitHub Releases outbound-only over HTTPS every `3 min` (`+30 s` jitter) via `ops/scripts/deploy-pull.sh`:
  - **Idempotent SHA-256 Skip:** Compares remote `.sha256` (`<= 256 B`) against live `/opt/mission-control/app` before downloading the binary — zero download and zero restart when already up to date.
  - **Concurrency Guard (`flock`):** Non-blocking lock (`/opt/mission-control/deploy.lock`) prevents overlapping timer or manual runs.
  - **Automatic Rollback & Quarantine (`AUTO_ROLLBACK=1`):** If restart or `/health` fails after swap, automatically restores `app.prev`, restarts `mission-control`, and quarantines the broken digest in `.failed-release.sha256` to prevent crash-loops until a newer fixed release ships.

## Launch the Interactive Lab

Ready to observe live heap allocations, Linux `VmRSS`, and tail-latency percentiles? Open the isolated [Systems Lab](/lab).
