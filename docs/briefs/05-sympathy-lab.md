# Requirements Brief 05 — Mechanical Sympathy Lab (Module 02)

> **Status:** FROZEN
> **Target Module:** Systems Lab Module 02 (`Sympathy Lab`)
> **Architecture References:** `docs/BLUEPRINT.md`, `docs/REDESIGN.md`, `AGENTS.md`

---

## 1. Problem & Success Criteria

Public visitors on `/lab` need an interactive, hardware-grounded demonstration of how CPU cache-line boundaries and memory layout govern throughput on real Linux hardware without destabilizing the shared editorial server.

Observable success criteria:
1. Visitors can unlock and use the `02 Sympathy Lab` tab on `/lab` to run two live paired A/B microbenchmarks: **False Sharing** (shared cache-line counters vs. 64-byte-isolated counters) and **Memory Layout** (Array-of-Structs vs. Struct-of-Arrays hot-field scan).
2. Each run executes both variants back-to-back within a single queued job, streams live progress to all connected spectators, and displays raw wall-clock duration, nanoseconds per operation, throughput, direct speedup multiplier, and an accurate 64-byte cache-line and memory-layout visual derived from real offsets and alignments.
3. First-time visitors and zero-script crawlers opening tab `02` immediately see a pre-populated deterministic baseline snapshot with zero placeholder dashes, and deep links to `/lab` with Sympathy Lab query parameters select the requested tab and preset automatically.
4. Running Sympathy Lab under full public concurrency never disrupts editorial page latency, never allocates heap memory inside timed measurement loops, and preserves the server's `< 80 MiB` idle resident-memory target.

---

## 2. Explicit Non-Goals

- **No kernel hardware performance counters (PMU):** Direct L1/L2/L3 cache-miss register reads are excluded because unprivileged production sandboxes typically block them; timing, throughput, speedup ratio, and exact layout visuals carry the explanation.
- **No persistent run history or database:** Results are ephemeral in-memory live streams plus the latest in-memory snapshot for spectators.
- **No separate concurrent execution slot:** Sympathy Lab will not execute in parallel with Load Arena.
- **No Phase 2 Binary WAL (`03`) or Phase 3 Raft Consensus (`04`) work:** Strictly out of scope for this session.
- **No telemetry leakage onto editorial routes:** All live controls, streams, and metrics remain strictly isolated inside `/lab`.

---

## 3. Actors & Trust Model

- **Public Web Visitors (Untrusted):** Can connect to `/lab`, observe live telemetry and spectate active runs, and submit bounded Sympathy Lab job requests or cancel their own queued job. All client inputs are treated as hostile and must be strictly validated before queueing.
- **Concurrent Spectators:** Up to `200` global WebSocket viewers (`5` connections per IP) receive synchronized queue status, live run progress, and final paired A/B results regardless of which `/lab` tab they currently view.
- **Shared Workload Arbitrator:** Sympathy Lab and Load Arena share a single global `1`-active-job execution slot and a shared FIFO queue so no two heavy benchmarks ever contend for CPU or cache simultaneously.

---

## 4. Core Invariants & Hard Bounds

1. **Zero-Allocation Hot Loops:** Neither the False Sharing nor the AoS-vs-SoA timed measurement loops may allocate or free heap memory during measurement.
2. **Pre-Allocated Fixed Arena (`<= 32 MiB` combined):** Both AoS and SoA datasets are allocated once at startup inside a fixed ceiling of `32 MiB` combined so total process idle resident memory stays `< 80 MiB` (well within the `512 MiB` soft / `1 GiB` hard service memory limits).
3. **Anti-Elision Integrity:** Both benchmark kernels must produce an observable reduction checksum consumed after timing stops so the optimizing compiler cannot eliminate work or synthesize zero-nanosecond results.
4. **Measurement Honesty:** The server always reports raw observed timings and speedup ratios without clamping, faking, or hiding inversions (`< 1.0x`); when host CPU contention or low core availability limits speedup (`<= 1.05x` or `< 2` cores), the UI displays a neutral telemetry note.
5. **Global Execution & Rate Bounds:**
   - Active heavy jobs globally (Load Arena + Sympathy Lab combined): `1`
   - Shared FIFO waiting queue depth: `32` (`1` queued job per IP)
   - Per-IP submission cooldown: `1` job per `5,000 ms`
   - Maximum total job duration (hard watchdog): `5,000 ms`
   - Per-half fair execution cap: `2,250 ms` for Baseline (Phase A) and `2,250 ms` for Optimized (Phase B), leaving `500 ms` safety headroom inside the global watchdog
   - Maximum client WebSocket frame size: `16,384` bytes
   - Live progress emission interval: `<= 200 ms` cadence during active runs
6. **Experiment Input Bounds (with Quick / Standard / Heavy presets populating them):**
   - **False Sharing:** worker threads `2..=8` (clamped at runtime to configured/host worker cap, default `4`); iterations per thread `1,000,000..=50,000,000` (default `10,000,000`).
   - **AoS vs. SoA:** entity slice `65,536..=262,144` (default `262,144`); scan passes `1..=16` (default `4`).
7. **Editorial & Zero-Dependency Preservation:** Zero runtime JavaScript dependencies (`ADR-0001`), zero telemetry scripts or markup on editorial routes, and no unapproved third-party dependencies.

---

## 5. Failure & Edge-Case Policy

- **Malformed or Out-of-Bounds Input:** Reject immediately at the ingress boundary with a structured protocol error; never enqueue or allocate.
- **Queue Full or Per-IP Cooldown Active:** Reject immediately with explicit rejection reason and retry delay (when rate-limited), identical to Load Arena.
- **Per-Half Time Cap Reached (`2,250 ms`):** Stop the running half cooperatively at a clean boundary, record actual completed operations and elapsed nanoseconds, proceed to the second half so visitors still receive a rate-based (`ns/op` and throughput) speedup comparison, and mark the run termination as time-bounded (`timeout`).
- **Hard Watchdog (`5,000 ms`) or Server Shutdown:** Signal cooperative stop across all benchmark threads immediately, join threads cleanly without leaking OS threads, release the global execution slot, and emit a terminal run event with `timeout` or `cancelled`.
- **Submitter Disconnects Mid-Run:** If the job is still queued, remove it; if already running, allow the active run to finish broadcasting to remaining spectators rather than abruptly discarding live observations.
- **Single-Core or Noisy-Neighbor VPS Variance:** Complete normally with raw measurements and attach a neutral host-environment advisory in the UI rather than failing or distorting numbers.
- **Invalid URL Deep-Link Parameters:** Silently fall back to safe default tab/preset values without throwing client errors.

---

## 6. Open Risks / Deferred Decisions

- **2-vCPU VPS Contention Magnitude:** On a 2-vCPU VPS, 4-thread False Sharing runs with OS time-slicing over 2 cores; exact speedup ratios will be validated empirically during implementation tests. (`DEFERRED` to empirical benchmark tuning inside `jit-spec`.)
- **Explicit SIMD Intrinsics vs. Auto-Vectorized SoA Loops:** Whether AoS-vs-SoA relies purely on portable auto-vectorization or platform-specific SIMD paths is `DEFERRED` to `jit-spec` (must keep static `musl` builds clean and portable).
- **Interactive Working-Set / Hot-Field Selector:** Allowing visitors to toggle different field-stride subsets beyond the primary hot-field scan is `DEFERRED` to a future polish pass if needed.

---

## 7. Settled Trade-Off Decisions

| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| **Benchmark Run Model** | Paired A/B execution inside a single `<= 5 s` job | Single-variant job per run (manual Slot A then Slot B) | Splits the `5 s` time budget across two halves and introduces a richer paired result contract compared to Load Arena. |
| **AoS/SoA Memory Allocation** | Pre-allocated fixed startup arena capped at `<= 32 MiB` combined (`<= 262,144` entities) | Full `1,000,000`-entity startup arena (`~128+ MiB`); lazy per-run allocation | Smaller maximum entity count than the original 1M blueprint figure in exchange for keeping idle resident memory `< 80 MiB` and preserving zero-alloc steady state. |
| **Workload Concurrency** | Single shared global execution queue with Load Arena (`1` active job total) | Independent concurrent slot for Sympathy Lab | Visitors running Load Arena and Sympathy Lab wait in one shared FIFO queue instead of running simultaneously, preventing cross-lab cache/CPU measurement distortion. |
| **Per-Half Timeout Policy** | Fair `2,250 ms` cap per half with rate-based (`ns/op`) comparison on cap | Abort whole run without speedup ratio if Phase A exceeds target duration | Completed operation totals may differ between Phase A and Phase B on severely throttled hosts, requiring clear `timeout` tagging in the UI. |
| **Cache-Miss Visibility** | Wall-clock `ns/op`, throughput, speedup ratio, and exact 64 B layout visual | Kernel PMU hardware counters (`perf` events) | Cannot display exact hardware L1/L2 miss counts from CPU registers in exchange for universal compatibility inside hardened systemd/VPS sandboxes. |
