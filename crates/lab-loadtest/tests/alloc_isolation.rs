//! Dedicated global-allocator integration test binary for Oracle 8 & memory-isolation checks:
//! - `LoadArena::new()` retained heap footprint parity with `allocated_bytes()` (`<= MAX_ARENA_BYTES`)
//! - `SerializationRkyv` + all 3 Contention modes perform strictly `0` heap allocations
//! - `SerializationJson` allocates `>= total_ops` and cleanly returns net heap delta to `0`
//! - `InvalidConfig`, `InvalidJobId`, and pre-stopped `StopSignal` allocate strictly `0` bytes.

use lab_loadtest::{LoadArena, MAX_ARENA_BYTES, RunnerConfig, StopSignal};
use protocol_schema::{
    LoadBenchmarkMode, LoadJobRequest, MAX_SAFE_JS_INT, RunTerminationReason, ValidatedLoadJob,
};
use telemetry_alloc::TrackingAllocator;

#[global_allocator]
static ALLOC: TrackingAllocator = TrackingAllocator::new();

fn make_job(mode: LoadBenchmarkMode, duration_ms: u32, payload_bytes: u16) -> ValidatedLoadJob {
    ValidatedLoadJob::try_from(LoadJobRequest {
        mode,
        concurrency: 2,
        duration_ms,
        payload_bytes,
    })
    .expect("valid job")
}

#[test]
fn oracle_8_zero_alloc_modes_vs_json_and_arena_footprint_parity() {
    // Warm up one-time thread-local scratch state (e.g. rkyv serializer arena) before measuring
    // `LoadArena::new()` retained heap footprint.
    let warmup = LoadArena::new().expect("warmup arena init");
    drop(warmup);

    let before_arena = ALLOC.snapshot();
    let arena = LoadArena::new().expect("arena init");
    let after_arena = ALLOC.snapshot();
    let retained_delta = after_arena.run_delta_since(before_arena);
    assert!(retained_delta.alloc_bytes_delta > 0);
    let retained_bytes = retained_delta.alloc_bytes_delta as usize;
    assert!(retained_bytes <= MAX_ARENA_BYTES);
    // `allocated_bytes()` includes both heap payload/table bytes and inline mutex/rwlock arrays,
    // so reported bytes must be >= retained heap bytes (no under-reporting).
    assert!(
        arena.allocated_bytes() >= retained_bytes,
        "arena.allocated_bytes() ({}) under-reported retained heap ({})",
        arena.allocated_bytes(),
        retained_bytes
    );

    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: 5_000,
        progress_interval_ms: 100,
        max_ops_per_worker: 20_000,
    };

    // 1. All 4 zero-allocation modes must report strictly 0 allocations during the run.
    let zero_alloc_modes = [
        LoadBenchmarkMode::SerializationRkyv,
        LoadBenchmarkMode::ContentionMutex,
        LoadBenchmarkMode::ContentionRwLock,
        LoadBenchmarkMode::ContentionLockFree,
    ];
    let mut ticks = Vec::with_capacity(64);
    let stop = StopSignal::new();

    for (idx, mode) in zero_alloc_modes.into_iter().enumerate() {
        ticks.clear();
        let job = make_job(mode, 250, 1_024);
        let summary = arena
            .run_job(
                800 + idx as u64,
                job,
                &config,
                &stop,
                || ALLOC.snapshot(),
                |tick| {
                    if ticks.len() < ticks.capacity() {
                        ticks.push(tick);
                    }
                },
            )
            .expect("zero-alloc mode run must succeed");

        assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);
        assert!(summary.total_ops > 0);
        assert_eq!(
            summary.alloc_count_delta, 0,
            "{mode:?} must perform zero heap allocations during run (got {})",
            summary.alloc_count_delta
        );
        assert_eq!(
            summary.alloc_bytes_delta, 0,
            "{mode:?} must have zero net heap delta (got {})",
            summary.alloc_bytes_delta
        );
    }

    // 2. SerializationJson must allocate per op and return live heap usage cleanly to 0.
    ticks.clear();
    let json_job = make_job(LoadBenchmarkMode::SerializationJson, 300, 1_024);
    let json_summary = arena
        .run_job(
            810,
            json_job,
            &config,
            &stop,
            || ALLOC.snapshot(),
            |tick| {
                if ticks.len() < ticks.capacity() {
                    ticks.push(tick);
                }
            },
        )
        .expect("json run must succeed");

    assert_eq!(
        json_summary.terminated_reason,
        RunTerminationReason::Completed
    );
    assert!(json_summary.total_ops > 0);
    assert!(
        json_summary.alloc_count_delta >= json_summary.total_ops,
        "SerializationJson must allocate at least once per op: alloc_count_delta={}, total_ops={}",
        json_summary.alloc_count_delta,
        json_summary.total_ops
    );
    assert_eq!(
        json_summary.alloc_bytes_delta, 0,
        "SerializationJson must cleanly free all per-op heap allocations (got {})",
        json_summary.alloc_bytes_delta
    );

    // 3. Entry validation rejections and pre-stopped StopSignal must perform 0 heap allocations.
    let invalid_cfg = RunnerConfig {
        max_worker_threads: 0,
        ..config
    };
    let s0 = ALLOC.snapshot();
    assert!(
        arena
            .run_job(
                1,
                json_job,
                &invalid_cfg,
                &stop,
                || ALLOC.snapshot(),
                |_| {}
            )
            .is_err()
    );
    assert!(
        arena
            .run_job(
                MAX_SAFE_JS_INT + 1,
                json_job,
                &config,
                &stop,
                || ALLOC.snapshot(),
                |_| {}
            )
            .is_err()
    );
    let pre_stopped = StopSignal::new();
    pre_stopped.cancel();
    let pre_summary = arena
        .run_job(
            2,
            json_job,
            &config,
            &pre_stopped,
            || ALLOC.snapshot(),
            |_| {},
        )
        .expect("pre-stopped must succeed");
    assert_eq!(pre_summary.total_ops, 0);
    let s1 = ALLOC.snapshot();
    assert_eq!(
        s1.run_delta_since(s0).alloc_count_delta,
        0,
        "validation rejections and pre-stopped fast path must allocate 0 times"
    );
}
