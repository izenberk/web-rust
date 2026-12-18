# Technical Spec 20 — Mechanical Sympathy Lab (Module 02)

## 1. Metadata & Ownership Mode

- **Status:** `LOCKED` (approved by human; ready for implementation)
- **Target Paths & Ownership Modes:**
  - `crates/protocol-schema` — `shared-contract` (edit only after Status is `LOCKED`)
  - `crates/lab-sympathy` — `agent-delegated` (+ Rust concept walkthrough for human review)
  - `crates/server-control` — `agent-delegated`
  - `web-ui/` — `agent-delegated`
  - `crates/web-ssr` & `content/tools/mission-control.md` (status badge sync only) — `agent-delegated`
- **Linked Requirements Brief:** `docs/briefs/05-sympathy-lab.md` (`FROZEN`)
- **Dependencies Added:** **None.** Zero additions to `Cargo.toml` or `web-ui/package.json` (`ADR-0001` preserved).

---

## 2. Scope & Explicit Non-Goals

- **In Scope:**
  1. Additive v1 wire contracts (`PROTOCOL_VERSION = 1`) + `ts-rs` TypeScript bindings for Sympathy Lab jobs, progress, summaries, and cross-tab `QueueStatusSnapshot`.
  2. New synchronous, 100% safe-Rust `crates/lab-sympathy` crate implementing a pre-allocated `<= 32 MiB` `SympathyArena` and paired A/B runners for **False Sharing** and **AoS vs. SoA**.
  3. Generalizing `server-control` `Scheduler` + `ControlHub` + `run_workload_coordinator` + `/ws` to arbitrate both Load Arena and Sympathy Lab through the single global `1`-active-job / `32`-queue FIFO scheduler.
  4. Unlocking tab `02 Sympathy Lab` on `/lab` (`web-ui/`): presets + bounded parameter controls, paired A/B speedup & metrics deck, interactive 64-byte cache-line & AoS/SoA memory-layout Canvas/SVG visualizer, pre-populated baseline snapshot (zero `--` placeholders), URL deep-link parsing (`/lab?tab=sympathy&mode=...`), and cross-tab queue banners.
- **Explicit Non-Goals:** Kernel PMU counters (`perf_event_open`), persistent run storage, Binary WAL (`03`), Raft (`04`), or any telemetry elements on editorial routes (`/`, `/articles*`, `/tools*`, `/about`).

---

## 3. Public Contracts & Constants

### 3.1 `crates/protocol-schema` (`constants.rs` & `wire.rs`)

```rust
pub const SYMPATHY_MIN_THREADS: u16 = 2;
pub const SYMPATHY_MAX_THREADS: u16 = 8;
pub const SYMPATHY_MIN_ITERS_PER_THREAD: u64 = 1_000_000;
pub const SYMPATHY_MAX_ITERS_PER_THREAD: u64 = 50_000_000;
pub const SYMPATHY_MIN_ENTITIES: u32 = 65_536;
pub const SYMPATHY_MAX_ENTITIES: u32 = 262_144;
pub const SYMPATHY_MIN_PASSES: u16 = 1;
pub const SYMPATHY_MAX_PASSES: u16 = 16;
pub const SYMPATHY_HALF_TIMEOUT_MS: u32 = 2_250;
pub const SYMPATHY_MAX_SPEEDUP_X100: u32 = 100_000; // 1000.00x ceiling
```

Wire additions (all deriving `Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS`; all `u64` fields validated `<= MAX_SAFE_JS_INT`):
- `SympathyExperimentMode`: `FalseSharing` | `AosVsSoa` (`snake_case`).
- `SympathyPhase`: `Baseline` | `Optimized` (`snake_case`).
- `SympathyJobRequest` (`#[serde(tag = "mode", rename_all = "snake_case")]`):
  - `FalseSharing { threads: u16, iterations_per_thread: u64 }`
  - `AosVsSoa { entity_count: u32, passes: u16 }`
- `ValidatedSympathyJob` (constructible only via `TryFrom<SympathyJobRequest, Error = ProtocolError>`):
  - Enforces `SYMPATHY_MIN_THREADS..=SYMPATHY_MAX_THREADS`, `SYMPATHY_MIN_ITERS_PER_THREAD..=SYMPATHY_MAX_ITERS_PER_THREAD`, `SYMPATHY_MIN_ENTITIES..=SYMPATHY_MAX_ENTITIES`, `SYMPATHY_MIN_PASSES..=SYMPATHY_MAX_PASSES`.
- `ClientMessage` / `StrictClientMessage` (`deny_unknown_fields`): add `SubmitSympathyJob(SympathyJobRequest)`.
- `ValidatedClientCommand`: add `SubmitSympathyJob(ValidatedSympathyJob)`.
- `QueueStatusSnapshot`: add `#[serde(default)] pub active_sympathy_mode: Option<SympathyExperimentMode>`.
  - Cross-field invariant in `validate_server_envelope`: `active_mode` and `active_sympathy_mode` are mutually exclusive; `active_job_id.is_some() == (active_mode.is_some() || active_sympathy_mode.is_some())`.
- `SympathyHalfMetrics`: `{ elapsed_us: u64, total_ops: u64, ops_per_sec: u64, ns_per_op_x100: u64, bytes_processed: u64, cache_line_util_pct: u8, checksum: u64, terminated_reason: RunTerminationReason }`.
- `SympathyProgressTick`: `{ job_id: u64, mode: SympathyExperimentMode, phase: SympathyPhase, elapsed_ms: u32, progress_pct: u8, ops_completed: u64 }`.
- `SympathyRunSummary`: `{ job_id: u64, mode: SympathyExperimentMode, effective_threads: u16, host_available_parallelism: u16, elapsed_ms: u32, terminated_reason: RunTerminationReason, baseline: SympathyHalfMetrics, optimized: SympathyHalfMetrics, speedup_x100: u32, alloc_bytes_delta: i64, alloc_count_delta: u64 }`.
- `ServerMessage`: add `SympathyProgress(SympathyProgressTick)` and `SympathyCompleted(SympathyRunSummary)`.

### 3.2 `crates/lab-sympathy` (New Crate — Zero `unsafe`, Deny Panics)

Crate root enforces `#![forbid(unsafe_code)]` and `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]`.

```rust
pub const CACHE_LINE_BYTES: usize = 64;
pub const SYMPATHY_MAX_ARENA_BYTES: usize = 32 * 1024 * 1024; // 32 MiB exact
pub const SYMPATHY_MAX_WORKER_THREADS: usize = 8;
pub const FALSE_SHARING_CHUNK_OPS: u64 = 4_096;
pub const AOS_SOA_CHUNK_ENTITIES: usize = 4_096;
pub const SYMPATHY_PROGRESS_INTERVAL_MS: u64 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SympathyRunnerConfig {
    pub max_worker_threads: usize, // clamped 2..=SYMPATHY_MAX_WORKER_THREADS
    pub per_half_timeout_ms: u32,  // clamped 100..=SYMPATHY_HALF_TIMEOUT_MS
    pub progress_interval_ms: u64, // clamped 10..=1_000
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum SympathyError {
    #[error("arena memory budget exceeded: {actual} > {max} bytes")]
    ArenaBudgetExceeded { actual: usize, max: usize },
    #[error("invalid sympathy runner configuration: {reason}")]
    InvalidConfig { reason: &'static str },
}

pub struct SympathyArena { /* pre-allocated AoS + SoA + packed/padded counters */ }
impl SympathyArena {
    pub fn new() -> Result<Self, SympathyError>;
    pub const fn entity_capacity(&self) -> usize; // 262_144
    pub fn allocated_bytes(&self) -> usize;       // == 33_554_432 (32 MiB)
    pub fn run_job<FAlloc, FProgress>(
        &self,
        job_id: u64,
        job: ValidatedSympathyJob,
        cfg: &SympathyRunnerConfig,
        stop: &lab_loadtest::StopSignal,
        alloc_snapshot: FAlloc,
        on_progress: FProgress,
    ) -> Result<SympathyRunSummary, SympathyError>
    where
        FAlloc: Fn() -> telemetry_alloc::AllocSnapshot,
        FProgress: FnMut(SympathyProgressTick);
}
```

### 3.3 `crates/server-control` & `web-ui/` Integration

- `scheduler.rs`: Replace `QueuedJob.job: ValidatedLoadJob` with `QueuedJob.job: WorkloadJob` (`enum WorkloadJob { Load(ValidatedLoadJob), Sympathy(ValidatedSympathyJob) }`). Preserve `submit_job` compatibility or add `submit_workload_job`; `QueueStatusSnapshot` populates `active_mode` for `Load` and `active_sympathy_mode` for `Sympathy`.
- `hub.rs`: Hold `sympathy_arena: Arc<SympathyArena>` (allocated once at startup alongside `LoadArena`) and `sympathy_progress_tx: watch::Sender<(u64, Option<SympathyProgressTick>)>`. `execute_single_job` dispatches either `Load` or `Sympathy` onto `rt-workload` under the exact same `5_000 ms` `rt-control` watchdog and `ActiveRunCleanup` guard.
- `ws.rs`: Handle `ValidatedClientCommand::SubmitSympathyJob(job)` and stream `ServerMessage::SympathyProgress` (latest-wins `watch`) + `ServerMessage::SympathyCompleted` (broadcast direct).
- `web-ui/`:
  - Sync `web-ui/src/generated/protocol/` via `ts-rs` and extend `protocol/codec.ts` with strict runtime validation for `SubmitSympathyJob`, `SympathyProgress`, `SympathyCompleted`, and `active_sympathy_mode`.
  - Extend `router.ts` to parse `/lab?tab=sympathy&mode=false_sharing|aos_vs_soa&...` with fail-safe fallback to defaults on invalid query params.
  - Unlock `02 Sympathy Lab` tab (`LIVE` pill), render presets (`Quick`, `Standard`, `Heavy`), bounded form inputs, paired A/B speedup & metrics cards, 64-byte Cache Line & AoS/SoA memory-layout Canvas visualizer, pre-populated baseline snapshot (zero `--` on initial load), and host-variance advisory when `speedup_x100 <= 105` or `host_available_parallelism < 2`.

---

## 4. Data Layout & Execution Mechanics

### 4.1 Exact Memory Layout (`crates/lab-sympathy`)

- **AoS `Entity` (`#[repr(C, align(64))]`, compile-time asserted `size_of == 64`, `align_of == 64`):**
  - Offset `0..4`: `pos_x: f32` (hot)
  - Offset `4..8`: `vel_x: f32` (hot)
  - Offset `8..12`: `weight: f32` (hot)
  - Offset `12..16`: `flags: u32` (hot)
  - Offset `16..64`: `cold: [u64; 6]` (cold padding/metadata; untouched during hot scan)
  - `Box<[Entity]>` length `262_144` = `16,777,216 B` (`16 MiB`), `cache_line_util_pct = 25`.
- **SoA `EntityColumns`:**
  - `pos_x: Box<[f32]>` (`1 MiB`), `vel_x: Box<[f32]>` (`1 MiB`), `weight: Box<[f32]>` (`1 MiB`), `flags: Box<[u32]>` (`1 MiB`), `cold: Box<[[u64; 6]]>` (`12 MiB`).
  - Total `16,777,216 B` (`16 MiB`); hot scan reads only the `4 MiB` hot columns (`cache_line_util_pct = 100`).
  - Combined startup heap allocation: `33,554,432 B` (`32 MiB` exact `<= SYMPATHY_MAX_ARENA_BYTES`). Deterministic non-zero LCG initialization at startup pre-faults pages cleanly.
- **False Sharing Counter Banks:**
  - `PackedCounters` (`#[repr(C, align(64))] { slots: [AtomicU64; 8] }`): `size_of == 64 B` (`1` shared cache line, `cache_line_util_pct = 100 / effective_threads` effective ownership or `12%` at 8 threads; specifically report `100 / effective_threads` rounded to `u8`, clamped `1..=100` for packed vs. `100` for padded).
  - `PaddedCounter` (`#[repr(C, align(64))] { value: AtomicU64 }`, `size_of == 64 B`): `PaddedCounters { slots: [PaddedCounter; 8] }` (`512 B`, `1` dedicated 64 B line per thread).

### 4.2 Execution & Cancellation Flow (Sync Core, Async Shell)

1. **Paired Sequential Execution:** Run `Phase::Baseline` (`Packed` or `AoS`), then immediately `Phase::Optimized` (`Padded` or `SoA`) unless `stop.is_cancelled()` (shutdown) or `stop.is_timed_out()` (outer `5 s` watchdog).
2. **Per-Half Fair Cap (`per_half_timeout_ms <= 2_250 ms`):** Each half records `half_deadline = half_start + Duration::from_millis(per_half_timeout_ms)`.
   - **False Sharing:** Reset slots to `0`, spawn `effective_threads = req.threads.min(cfg.max_worker_threads)` threads via `std::thread::scope`, synchronize on `Barrier::new(effective_threads + 1)` with coordinator, snapshot `alloc_before` and `Instant::now()`, release barrier. Workers execute `FALSE_SHARING_CHUNK_OPS` (`4_096`) `fetch_add(1, Ordering::Relaxed)` per chunk, checking `stop.is_stopped()` and `Instant::now() >= half_deadline` only between chunks. Join scope, snapshot `alloc_after`, consume summed counts via `std::hint::black_box`.
   - **AoS vs. SoA:** Single-threaded hot-field scan (`passes` iterations over `0..entity_count`, accumulating `(pos_x + vel_x * weight)` when `(flags & 1) != 0` in `AOS_SOA_CHUNK_ENTITIES` chunks) with zero allocations, checking `stop` + `half_deadline` between chunks and emitting throttled `SympathyProgressTick` (`<= 150 ms`), consuming final accumulator via `std::hint::black_box` and hashing to `checksum` (`<= MAX_SAFE_JS_INT`).
3. **Rate & Speedup Calculation (Integer-Safe, Zero Panics):**
   - `elapsed_us = duration.as_micros().max(1).min(MAX_SAFE_JS_INT as u128) as u64`
   - `ns_per_op_x100 = ((elapsed_ns as u128) * 100 / total_ops.max(1) as u128).clamp(1, MAX_SAFE_JS_INT as u128) as u64`
   - `speedup_x100 = ((baseline.ns_per_op_x100 as u128 * 100) / optimized.ns_per_op_x100.max(1) as u128).min(SYMPATHY_MAX_SPEEDUP_X100 as u128) as u32`
   - Never clamp `< 100` (`< 1.00x`) upward; preserve raw honest ratio.

---

## 5. Failure & Safety Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Frame `> 16 KiB` or unknown JSON fields | `decode_client_frame` length check + `deny_unknown_fields` | Return `ProtocolError::FrameTooLarge` / `MalformedJson`; reject before queueing | `0 B` heap alloc on oversize frame |
| Out-of-bounds `threads`, `iterations`, `entity_count`, or `passes` | `ValidatedSympathyJob::try_from` | Reject with `ProtocolError::FieldOutOfBounds` -> `ServerError(OutOfBounds)` | `0 B` alloc; never enqueued |
| Concurrent flood / cross-lab spam (Load + Sympathy) | Shared `Scheduler` (`1` active, `32` FIFO, `1/IP`, `5 s` cooldown) | Emit `JobRejected(QueueFull | ClientAlreadyQueued | RateLimited)` | Bounded `32` queue slots |
| Phase A (e.g. heavy False Sharing) runs slow on busy VPS | Chunk-boundary `Instant::now() >= half_deadline` (`2_250 ms`) | Stop Phase A cleanly (`TimeoutClamped`), still run Phase B for fair rate comparison | `<= 2_250 ms` per half |
| Global `5_000 ms` watchdog or SIGTERM shutdown | `rt-control` watchdog calls `stop.trigger_timeout()` / `stop.cancel()` | Workers exit at next chunk (`<= 4_096` ops), `thread::scope` joins all threads, release slot | `<= 5_000 ms`; `0` leaked threads |
| Submitter disconnects while queued vs. active | `Scheduler::unregister_connection` | Remove if waiting; continue broadcasting to spectators if active | `0` leaked queue entries |
| Single-core host or VPS noisy-neighbor inversion (`speedup <= 1.05x`) | Raw `speedup_x100` & `host_available_parallelism` in summary | Emit truthful raw numbers; UI displays neutral host-variance advisory | None |
| Malformed `/lab?tab=sympathy&...` URL query params | `web-ui/src/router.ts` allowlist + range parser | Ignore invalid params, render safe defaults with non-blocking notice | Client-only; no WS frame sent |

---

## 6. Falsifiable Acceptance Oracles

1. **Compile-Time Layout & Budget Oracles (`lab-sympathy`):**
   - `size_of::<Entity>() == 64`, `align_of::<Entity>() == 64`, `size_of::<PackedCounters>() == 64`, `size_of::<PaddedCounter>() == 64`, `size_of::<PaddedCounters>() == 512`.
   - `SympathyArena::new().unwrap().allocated_bytes() == 33_554_432` (`<= SYMPATHY_MAX_ARENA_BYTES`).
2. **Protocol Ingress & Cross-Field Validation Oracles (`protocol-schema`):**
   - Valid `SubmitSympathyJob` (both `false_sharing` and `aos_vs_soa`) decodes; unknown fields, `threads = 1` or `9`, `iterations = 999_999` or `50_000_001`, `entity_count = 65_535` or `262_145`, `passes = 0` or `17` all return exact `ProtocolError` variants.
   - `validate_server_envelope` rejects `QueueStatusSnapshot` when both `active_mode` and `active_sympathy_mode` are `Some(_)`, or when `active_job_id` disagrees with mode presence.
   - `ts-rs` bindings export cleanly and match `web-ui/src/generated/protocol/`.
3. **Zero-Alloc Hot Loop & Anti-Elision Oracles (`lab-sympathy`):**
   - Running both `FalseSharing` and `AosVsSoa` with a counting `alloc_snapshot` callback records `alloc_bytes_delta == 0` and `alloc_count_delta == 0` inside timed regions, and produces non-zero deterministic `checksum` values identical between AoS and SoA for the same `(entity_count, passes)`.
4. **Per-Half Timeout & Cancellation Oracles (`lab-sympathy`):**
   - With `per_half_timeout_ms = 100` and max iterations, Phase A stops cleanly near `100 ms` (`TimeoutClamped`), Phase B still executes and completes/clamps, total wall time stays `< 1_000 ms`, and `speedup_x100 > 0`.
   - Pre-cancelled `StopSignal` exits immediately with `RunTerminationReason::Cancelled` and `0` leaked threads.
5. **Shared Queue & Cross-Lab Isolation Oracles (`server-control`):**
   - Submitting a `Sympathy` job while a `Load` job is active enqueues it at `queue_position = 1`, updates `QueueStatusSnapshot` accurately when promoted (`active_mode = None, active_sympathy_mode = Some(...)`), broadcasts `SympathyProgress` + `SympathyCompleted` to spectators, and enforces shared `5 s` per-IP cooldown across both labs.
   - Editorial routes (`/`, `/articles`, `/tools`, `/about`) remain free of `/lab` telemetry markup/scripts, and idle process `VmRSS` stays `< 80 MiB`.
6. **Frontend & Full Quality Gate Oracles (`web-ui` + repo):**
   - Vitest unit tests verify `codec.ts` round-trips, `router.ts` `/lab?tab=sympathy&mode=...` deep-link parsing + invalid fallback, initial pre-populated Sympathy baseline (zero `--`), and host-advisory rendering when `speedup_x100 <= 105`.
   - `./scripts/quality-gates.sh` exits `0` cleanly (verified via `arlog_run_proof`).
