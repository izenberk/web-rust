# Spec 03: Internal Load Arena & Tail-Latency Benchmark Engine

## 1. Metadata & Ownership Mode
- **Target Paths:** `Cargo.toml` (add workspace member + `hdrhistogram`), `crates/lab-loadtest/`
- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (Review-driven learning: implement strictly from `LOCKED` spec + Rust concept walkthrough)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (`LOCKED`) + [01-protocol-schema.md](01-protocol-schema.md) (`LOCKED`) + [02-telemetry-alloc.md](02-telemetry-alloc.md) (`LOCKED`) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies (`crates/lab-loadtest`):**
  - `hdrhistogram` (`version = "7"`, `default-features = false`) — fixed-memory HDR tail-latency histograms
  - Existing workspace dependencies: `serde_json`, `rkyv`, `thiserror`
  - Workspace path dependencies: `protocol-schema`, `telemetry-alloc`

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - Add `crates/lab-loadtest` to workspace `members` and `hdrhistogram` (`default-features = false`) to `[workspace.dependencies]`.
  - Pre-allocated, immutable `LoadArena` (`<= 64 MiB` cap; ~2.5 MiB actual) holding 7 power-of-two payload tiers (`64..=4096` B × `64` distinct pre-serialized JSON & `rkyv` `BenchPayload` buffers) and fixed 64-slot contention targets (`Mutex<[u64; 64]>`, `RwLock<[u64; 64]>`, `[AlignedAtomicU64; 64]`).
  - Synchronous, panic-free benchmark runner executing any single `LoadBenchmarkMode` (`ContentionMutex`, `ContentionRwLock`, `ContentionLockFree`, `SerializationJson`, `SerializationRkyv`) from a `ValidatedLoadJob`.
  - Scoped bounded OS worker threads (`std::thread::scope`, hard cap `8`), cooperative `yield_now()` every `256` ops, `AtomicBool`-backed `StopSignal`, hard timeout enforcement (`<= 5_000 ms`), per-worker iteration ceiling, live `200 ms` `LoadProgressTick` callback with monotonic HDR percentiles, and final `LoadRunSummary` with `AllocSnapshot` deltas.
- **Explicit Non-Goals (Deferred to Later JIT Specs):**
  - Tokio runtime isolation (`rt-workload` vs `rt-control`), multiplayer job queue, per-IP rate limiting, WebSocket broadcasting, and `#[global_allocator]` installation (`04-server-control`).
  - Browser charts and side-by-side comparison UI (`05-web-ui-mvp`).
  - Phase 2/3 labs (`lab-sympathy`, `lab-storage`, `lab-consensus`).

## 3. Public Contracts & Constants

### Compile-Time Upper Bounds
```rust
pub const MAX_ARENA_BYTES: usize = 64 * 1024 * 1024; // 64 MiB hard pre-allocation cap
pub const PAYLOAD_TIER_COUNT: usize = 7;             // 64, 128, 256, 512, 1024, 2048, 4096 B
pub const PAYLOADS_PER_TIER: usize = 64;             // Distinct JSON + rkyv payloads per tier
pub const CONTENTION_SLOTS: usize = 64;              // Fixed slots in contention targets
pub const CONTENTION_READ_PERCENT: u8 = 80;          // 80% read / 20% write mix
pub const CONTENTION_OPS_PER_UNIT: usize = 4;        // Slots touched per measured contention op
pub const MAX_WORKER_THREADS: usize = 8;             // Hard physical OS thread cap per run
pub const YIELD_EVERY_N_OPS: u64 = 256;              // Cooperative yield cadence
pub const PROGRESS_TICK_INTERVAL_MS: u64 = 200;      // Default live progress tick interval
pub const MIN_PROGRESS_INTERVAL_MS: u64 = 10;        // Minimum allowed progress tick interval
pub const MAX_OPS_PER_WORKER: u64 = 50_000_000;      // Safety iteration ceiling per worker
pub const HIST_MAX_LATENCY_US: u64 = 5_000_000;      // 5 s upper bound (auto_resize disabled)
pub const HIST_SIGFIG: u8 = 2;                       // <= 1% relative error (~16 KiB/histogram)
```

### Public Types, Errors & Signatures (Sync, Panic-Free)
```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadTestError {
    InvalidConfig { field: &'static str, actual: u64, min: u64, max: u64 },
    InvalidJobId { job_id: u64 },
    ArenaBudgetExceeded { actual: usize, max: usize },
    ArenaInitFailed,
    HistogramInitFailed,
    ThreadSpawnFailed,
    BenchmarkIntegrityFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerConfig {
    pub max_worker_threads: usize, // [1..=MAX_WORKER_THREADS], default: (cpus - 1).clamp(1, 4)
    pub hard_timeout_ms: u32,      // [1..=MAX_LOAD_DURATION_MS], default: MAX_LOAD_DURATION_MS
    pub progress_interval_ms: u64, // [MIN_PROGRESS_INTERVAL_MS..=MAX_LOAD_DURATION_MS], default: 200
    pub max_ops_per_worker: u64,   // [1..=MAX_OPS_PER_WORKER], default: MAX_OPS_PER_WORKER
}

impl Default for RunnerConfig { /* Control-Plane-safe defaults */ }
impl RunnerConfig {
    pub fn validate(&self) -> Result<(), LoadTestError>;
}

/// Lock-free cooperative stop token backed by AtomicBool flags.
pub struct StopSignal { /* cancelled: AtomicBool, timed_out: AtomicBool */ }
impl StopSignal {
    pub const fn new() -> Self;
    pub fn cancel(&self);
    pub fn trigger_timeout(&self);
    pub fn is_stopped(&self) -> bool;
    pub fn is_cancelled(&self) -> bool;
    pub fn is_timed_out(&self) -> bool;
}

/// Immutable startup-allocated workload arena shared across runs (&self).
pub struct LoadArena { /* pre-built payload tiers + fixed 64-slot contention targets */ }
impl LoadArena {
    pub fn new() -> Result<Self, LoadTestError>;
    pub fn allocated_bytes(&self) -> usize;
    pub const fn tier_size_for(payload_bytes: u16) -> u16;

    pub fn run_job<S, P>(
        &self,
        job_id: u64,
        job: ValidatedLoadJob,
        config: &RunnerConfig,
        stop: &StopSignal,
        alloc_snapshot: S,
        on_progress: P,
    ) -> Result<LoadRunSummary, LoadTestError>
    where
        S: Fn() -> AllocSnapshot,
        P: FnMut(LoadProgressTick);
}
```
*Ownership justification:* `LoadArena::run_job` borrows `&self`, `&RunnerConfig`, and `&StopSignal` with zero cloning; `on_progress` and `alloc_snapshot` execute exclusively on the calling coordinator thread (no `Send`/`Sync` required on caller closures). Returned `LoadRunSummary` and emitted `LoadProgressTick` are flat `Copy`-like wire DTOs directly matching `protocol-schema`.

## 4. Data Layout / Execution Mechanics
- **Pre-Allocated Arena (`LoadArena::new`):**
  - Builds `7` tiers (`64, 128, 256, 512, 1024, 2048, 4096` B) × `64` deterministic `BenchPayload` items (`4` short tags + `tier_size` data bytes). Serializes each item once via `serde_json::to_vec` (`Box<[u8]>`) and `protocol_schema::archive_bench_payload` (`rkyv::util::AlignedVec`), verifying `access_bench_payload` succeeds during init.
  - Pre-allocates contention targets: `Mutex<[u64; 64]>`, `RwLock<[u64; 64]>`, and `Box<[AlignedAtomicU64; 64]>` where `#[repr(align(64))] struct AlignedAtomicU64(AtomicU64)`.
  - Sums exact buffer + table byte footprint into `allocated_bytes` and fails with `ArenaBudgetExceeded` if `> MAX_ARENA_BYTES`.
  - `tier_size_for(payload_bytes)` maps `payload_bytes.clamp(64, 4096).next_power_of_two().min(4096)` to tier index `0..7`.
- **Entry Validation & Fixed Histogram Allocation:**
  - Reject `job_id > MAX_SAFE_JS_INT` (`InvalidJobId`) and call `config.validate()?` **before** allocating histograms or spawning threads.
  - Compute `effective_threads = usize::from(job.concurrency()).min(config.max_worker_threads)`.
  - Pre-allocate `effective_threads` worker `Histogram<u64>`s + `1` shared cumulative `Histogram<u64>` via `Histogram::new_with_bounds(1, HIST_MAX_LATENCY_US, HIST_SIGFIG)` (`auto_resize = false`) **before** capturing `start_alloc`, and drop them **after** capturing `end_alloc`.
- **Thread Lifecycle & Panic-Safe Barrier Coordination (`std::thread::scope`):**
  - Fast-path already-stopped `StopSignal`s right after entry validation, returning a zero-op `LoadRunSummary` without allocating histograms or spawning threads.
  - Spawn `effective_threads` scoped workers via `std::thread::Builder::new().spawn_scoped(scope, ...)` (returning `Err(ThreadSpawnFailed)` and cleanly aborting any already-spawned workers on OS spawn failure).
  - Coordinator and workers coordinate via `Mutex<PhaseState>` + `Condvar` (`Setup -> Running -> Exiting`) with symmetric RAII guards (`AbortOnDrop` on coordinator, `WorkerFinishGuard` on each worker) so unwind on either side sets `aborted = true` and notifies all waiters, preventing deadlock:
    1. Workers spawn, increment `ready_workers`, notify coordinator, and wait for `Running` (or `aborted`).
    2. Once all `effective_threads` are ready, coordinator captures `start_alloc = alloc_snapshot()`, `run_start = Instant::now()`, computes `effective_duration_ms = job.duration_ms().min(config.hard_timeout_ms)` and `deadline = run_start + Duration::from_millis(u64::from(effective_duration_ms))`, and flips phase to `Running`.
    3. While `finished_workers < effective_threads && !state.aborted`, coordinator waits on `Condvar::wait_timeout(progress_interval)` (waking immediately on early finish/abort), emits `LoadProgressTick` to `on_progress`, and spaces the next tick from `Instant::now() + progress_interval` *after* `on_progress` returns.
    4. When `finished_workers == effective_threads` (or `aborted`), coordinator captures `end_alloc = alloc_snapshot()`, `raw_elapsed = run_start.elapsed()`, and `(stop.is_cancelled(), stop.is_timed_out())` *before* flipping phase to `Exiting`, notifying workers, and joining.
- **Worker Hot Loop & Mode Semantics:**
  - Each worker holds a deterministic SplitMix64/xorshift64* PRNG seeded from `(job_id, worker_idx)` (zero deps, zero heap).
  - Loop stops when `stop.is_stopped()`, `internal_abort`, `op_start >= deadline`, or `worker_ops >= config.max_ops_per_worker`.
  - Per-operation work (wrapped in `op_start = Instant::now()` / `op_end = Instant::now()` timing and `std::hint::black_box`):
    - **`ContentionMutex` / `ContentionRwLock`:** Pick start slot `idx = rng % 64` and op kind (`rng % 100 < 80` → read; else write). Lock (`unwrap_or_else(PoisonError::into_inner)`) and read/XOR-accumulate or wrapping-add `CONTENTION_OPS_PER_UNIT` (`4`) consecutive slots (wrapping mod 64).
    - **`ContentionLockFree`:** Same `idx` and 80/20 mix on `[AlignedAtomicU64; 64]`, performing `4` atomic `load(Relaxed)` (read) or `fetch_add(1, Relaxed)` (write) operations.
    - **`SerializationJson`:** Borrow `&[u8]` from selected payload tier (`slot = rng % 64`), deserialize `serde_json::from_slice::<BenchPayload>(bytes)`, checksum `id ^ data.len() ^ tags.len()`, drop immediately.
    - **`SerializationRkyv`:** Borrow `&[u8]` from selected payload tier (`slot = rng % 64`), validate zero-copy via `protocol_schema::access_bench_payload(bytes)`, checksum `archived.id.to_native() ^ archived.data.len() ^ archived.tags.len()` with **0 heap allocations**.
  - Record `op_end.saturating_duration_since(op_start).as_micros().min(HIST_MAX_LATENCY_US as u128) as u64` via `local_hist.saturating_record(lat_us)`.
  - Flush `local_hist` + `unflushed_ops` into `SharedAccumulator` (in-place, 0 alloc) whenever `op_end >= next_flush_at` on a sub-cadence `flush_interval = (progress_interval / 2).max(5 ms)` anchored to `run_start` so Tick #1 is always populated; call `std::thread::yield_now()` every `YIELD_EVERY_N_OPS` (`256`) ops; flush remaining delta once before leaving the loop.
- **Percentile Extraction, Clamping & Termination Reason:**
  - If `hist.is_empty()`, percentiles are all `0`. Otherwise let `raw_max = hist.max().min(HIST_MAX_LATENCY_US)` and compute `p50 = q(0.50).min(raw_max)`, `p95 = q(0.95).clamp(p50, raw_max)`, `p99 = q(0.99).clamp(p95, raw_max)`, `p999 = q(0.999).clamp(p99, raw_max)`, `max_us = raw_max` (guarantees strict monotonicity even with HDR bucket quantization).
  - `elapsed_ms = raw_elapsed.as_millis().min(u128::from(MAX_LOAD_DURATION_MS)) as u32`.
  - `ops_per_sec = if elapsed_ms == 0 { 0 } else { (u128::from(total_ops) * 1_000 / u128::from(elapsed_ms)).min(u128::from(MAX_SAFE_JS_INT)) as u64 }`.
  - `alloc_delta = end_alloc.run_delta_since(start_alloc)` with `alloc_bytes_delta` clamped to `±MAX_SAFE_JS_INT` and `alloc_count_delta` clamped to `<= MAX_SAFE_JS_INT`.
  - `terminated_reason`:
    1. `Cancelled` if `stop.is_cancelled()`
    2. `TimeoutClamped` if `stop.is_timed_out()` or `config.hard_timeout_ms < job.duration_ms()`
    3. `Completed` otherwise.

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| `concurrency = 64` on 1–2 core VPS | `min(concurrency, config.max_worker_threads)` + `yield_now()` | Cap physical OS threads (`<= 8`), yield every `256` ops | `<= 8` threads, Control Plane responsive |
| Invalid `RunnerConfig` (e.g., `0` or `9` threads, `hard_timeout_ms > 5_000`) | `config.validate()` pre-check | Return `Err(InvalidConfig)` before allocating/spawning | `0` threads spawned, `0 B` allocated |
| `job_id > MAX_SAFE_JS_INT` | Entry check | Return `Err(InvalidJobId)` before allocating/spawning | `0` threads spawned, `0 B` allocated |
| Non-power-of-two `payload_bytes` (e.g., `1000`) | `tier_size_for` rounding | Select pre-allocated `1024 B` tier without reallocating | `0 B` runtime heap allocated |
| Latency spike `> 5_000_000 us` | `saturating_record` + `auto_resize = false` | Clamp sample to `HIST_MAX_LATENCY_US`, never resize | Fixed `<= 16 KiB` per histogram |
| HDR bucket quantization `value_at_quantile > max()` | Explicit monotonic clamp to `raw_max` | Enforce `p50 <= p95 <= p99 <= p999 <= max` | `O(1)`, passes `validate_server_envelope` |
| OS jitter pushes wall clock past `5_000 ms` | `.min(MAX_LOAD_DURATION_MS)` clamp | Clamp `elapsed_ms <= 5_000` | Always passes `validate_server_envelope` |
| Cooperative stop (`cancel` / `trigger_timeout`) mid-run | `StopSignal` checked every `<= 256` ops + `Condvar` wake | Stop promptly, return partial stats with `Cancelled` / `TimeoutClamped` | Stops within one yield batch |
| Caller `on_progress` panics mid-run | `AbortOnDrop` RAII guard on coordinator | Signal workers to abort + wake `Condvar` before scope join | Zero thread deadlock or orphan threads |
| Poisoned `Mutex`/`RwLock` | `unwrap_or_else(PoisonError::into_inner)` | Recover inner state without panicking | Zero panic surface |

## 6. Falsifiable Acceptance Oracles
1. **Arena Budget & Tier Mapping:** `LoadArena::new()` succeeds with `0 < arena.allocated_bytes() <= MAX_ARENA_BYTES` (expected `< 8 MiB`); `tier_size_for` maps `64 -> 64`, `65 -> 128`, `1000 -> 1024`, `4096 -> 4096`.
2. **All 5 Modes Smoke & Wire-Contract Parity:** Running every `LoadBenchmarkMode` (`250 ms`, `concurrency = 2`, `payload_bytes = 512`) returns `Ok(summary)` with `terminated_reason == Completed`, `total_ops > 0`, monotonic `LatencyPercentilesUs`, and wrapping both emitted `LoadProgressTick`s and final `LoadRunSummary` in `ServerEnvelope` passes `protocol_schema::validate_server_envelope`.
3. **Config & Job ID Validation Gate:** `max_worker_threads = 0`, `max_worker_threads = 9`, `hard_timeout_ms = 0`, `hard_timeout_ms = 5_001`, `progress_interval_ms = 9`, `max_ops_per_worker = 0` each return `Err(LoadTestError::InvalidConfig)` with exact field name; `job_id = MAX_SAFE_JS_INT + 1` returns `Err(LoadTestError::InvalidJobId)`.
4. **Thread Cap & Concurrency Clamping:** Submitting `ValidatedLoadJob` with `concurrency = 64` and `config.max_worker_threads = 2` completes cleanly within `250 ms` without spawning `> 2` worker threads.
5. **Cooperative Cancellation (`Cancelled`):** A `5_000 ms` job cancelled via `stop.cancel()` from another thread after `80 ms` returns `Ok(summary)` in `< 500 ms` with `terminated_reason == RunTerminationReason::Cancelled` and `total_ops > 0`.
6. **Hard Timeout Clamping (`TimeoutClamped`):** Running a `5_000 ms` `ValidatedLoadJob` with `config.hard_timeout_ms = 120` (and separately via `stop.trigger_timeout()` after `80 ms`) returns `Ok(summary)` with `terminated_reason == RunTerminationReason::TimeoutClamped`, `elapsed_ms <= 5_000`, and monotonic partial percentiles.
7. **Live Progress Ticks:** Running a `600 ms` job with `progress_interval_ms = 100` invokes `on_progress` at least `2` times with non-decreasing `elapsed_ms` and `total_ops`, and monotonic latency percentiles on every tick.
8. **Zero-Allocation `rkyv` vs. Allocating `serde_json` Oracle:** In a dedicated integration test binary installing `#[global_allocator] static ALLOC: TrackingAllocator = TrackingAllocator::new();`, running `SerializationRkyv` with a pre-allocated progress buffer reports `alloc_count_delta == 0` and `alloc_bytes_delta == 0`, while running `SerializationJson` reports `alloc_count_delta >= total_ops` (`> 0`).
9. **Iteration Ceiling Enforcement:** Running with `config.max_ops_per_worker = 500` and `max_worker_threads = 2` (`concurrency = 2`, `duration_ms = 5_000`) stops early with `total_ops == 1_000` and `terminated_reason == Completed`.
10. **Zero-Panic Property Check:** Synthetic edge histograms (empty, single value `0`, single value `HIST_MAX_LATENCY_US`, skewed distributions across `0..=HIST_MAX_LATENCY_US`) always produce monotonic `LatencyPercentilesUs` passing `validate_server_envelope` with zero panics.
