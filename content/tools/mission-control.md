---
slug: mission-control
category: mcp
name: Systems Mission Control & Lab Architecture
tagline: Dual-runtime Rust web server powering both this editorial platform and the isolated /lab benchmark arena.
version: 0.2.0
summary: Architecture, runtime isolation boundaries, WebSocket protocol limits, and pull-only static binary deployment specification for izenberk.com.
install_snippet: ./scripts/quality-gates.sh
sort_order: 30
---

## Dual-Runtime Process Isolation

`izenberk.com` runs as a single static `x86_64-unknown-linux-musl` binary containing two isolated Tokio runtimes:

- **`rt-control`:** Serves SSR HTML from a lock-free `ArcSwap` snapshot, embedded static assets and `/downloads/*` bundles, `/health`/`/healthz`, and the `/ws` `10 Hz` telemetry hub (used exclusively on `/lab`).
- **`rt-workload`:** Executes CPU-intensive contention and serialization benchmarks (`lab-loadtest`) inside a pre-allocated fixed memory arena, capped at `1` active global job and `5 s` hard execution timeout.

## Fail-Closed Production Guardrails

| Surface | Hard Bound | Enforcement |
| :--- | :--- | :--- |
| **WebSocket Ingress (`/ws`)** | `200` global viewers, `5`/IP, `16 KiB` max frame | Per-IP connection map + frame guard + `10 s` slow-viewer cutoff |
| **Load Arena Queue** | `1` active job, bounded FIFO queue, `1 job / 5 s` per IP | Fair multiplayer scheduler + cooperative cancellation token |
| **Article Studio (`/admin/*`)** | `500` articles max, `256 KiB` Markdown cap, `300 KiB` form cap | Cloudflare Access + constant-time app token + HMAC CSRF (`404` when unconfigured) |
| **Systemd Cgroup Sandbox** | `MemoryHigh=512M`, `MemoryMax=1G`, `CPUQuota=180%`, `TasksMax=64` | `ProtectSystem=strict`, `NoNewPrivileges=true`, `ReadWritePaths=/opt/mission-control` |

## Launch the Interactive Lab

Ready to observe live heap allocations, Linux `VmRSS`, and tail-latency percentiles? Open the isolated [Systems Lab](/lab).
