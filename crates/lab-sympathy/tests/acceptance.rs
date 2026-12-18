//! Falsifiable acceptance oracles for `crates/lab-sympathy` (Spec 20 Oracles 1, 3, 4).

use std::mem::{align_of, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lab_loadtest::StopSignal;
use lab_sympathy::{
    CACHE_LINE_BYTES, Entity, PackedCounters, PaddedCounter, PaddedCounters,
    SYMPATHY_MAX_ARENA_BYTES, SympathyArena, SympathyError, SympathyRunnerConfig,
};
use protocol_schema::{
    PROTOCOL_VERSION, RunTerminationReason, SYMPATHY_MAX_ENTITIES, SYMPATHY_MAX_ITERS_PER_THREAD,
    SYMPATHY_MIN_ENTITIES, SYMPATHY_MIN_ITERS_PER_THREAD, ServerEnvelope, ServerMessage,
    SympathyExperimentMode, SympathyJobRequest, ValidatedSympathyJob, validate_server_envelope,
};
use telemetry_alloc::{AllocSnapshot, TrackingAllocator};

#[global_allocator]
static TEST_ALLOC: TrackingAllocator = TrackingAllocator::new();

static TEST_SERIAL: Mutex<()> = Mutex::new(());

#[test]
fn oracle_1_compile_time_layout_and_32mib_arena_budget() {
    let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(size_of::<Entity>(), CACHE_LINE_BYTES);
    assert_eq!(align_of::<Entity>(), CACHE_LINE_BYTES);
    assert_eq!(size_of::<PackedCounters>(), CACHE_LINE_BYTES);
    assert_eq!(align_of::<PackedCounters>(), CACHE_LINE_BYTES);
    assert_eq!(size_of::<PaddedCounter>(), CACHE_LINE_BYTES);
    assert_eq!(align_of::<PaddedCounter>(), CACHE_LINE_BYTES);
    assert_eq!(size_of::<PaddedCounters>(), CACHE_LINE_BYTES * 8);

    let arena = SympathyArena::new().expect("arena constructs within 32 MiB budget");
    assert_eq!(arena.entity_capacity(), SYMPATHY_MAX_ENTITIES as usize);
    assert_eq!(arena.allocated_bytes(), 33_554_432);
    assert!(arena.allocated_bytes() <= SYMPATHY_MAX_ARENA_BYTES);
}

#[test]
fn oracle_3_zero_alloc_hot_loops_and_anti_elision_parity() {
    let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let arena = SympathyArena::new().expect("arena constructs");
    let cfg = SympathyRunnerConfig {
        max_worker_threads: 4,
        per_half_timeout_ms: 2_250,
        progress_interval_ms: 50,
    };
    let stop = StopSignal::new();

    // 1. AoS vs SoA: zero allocations inside timed regions & identical deterministic checksums.
    let aos_job = ValidatedSympathyJob::try_from(SympathyJobRequest::AosVsSoa {
        entity_count: SYMPATHY_MIN_ENTITIES,
        passes: 2,
    })
    .expect("valid aos job");

    let mut progress_count = 0usize;
    let aos_summary = arena
        .run_job(
            101,
            aos_job,
            &cfg,
            &stop,
            || TEST_ALLOC.snapshot(),
            |_tick| {
                progress_count += 1;
            },
        )
        .expect("aos run succeeds");

    assert_eq!(aos_summary.mode, SympathyExperimentMode::AosVsSoa);
    assert_eq!(aos_summary.effective_threads, 1);
    assert_eq!(aos_summary.alloc_bytes_delta, 0);
    assert_eq!(aos_summary.alloc_count_delta, 0);
    assert_eq!(aos_summary.baseline.cache_line_util_pct, 25);
    assert_eq!(aos_summary.optimized.cache_line_util_pct, 100);
    assert_eq!(
        aos_summary.baseline.total_ops,
        u64::from(SYMPATHY_MIN_ENTITIES) * 2
    );
    assert_eq!(
        aos_summary.optimized.total_ops,
        u64::from(SYMPATHY_MIN_ENTITIES) * 2
    );
    assert_ne!(aos_summary.baseline.checksum, 0);
    assert_eq!(
        aos_summary.baseline.checksum, aos_summary.optimized.checksum,
        "AoS and SoA must produce identical bit-exact deterministic checksums"
    );
    assert!(aos_summary.speedup_x100 > 0);

    // Wire-envelope validation must accept the produced summary cleanly.
    validate_server_envelope(&ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_000,
        msg: ServerMessage::SympathyCompleted(aos_summary),
    })
    .expect("AoS summary passes protocol validation");

    // Non-multiple-of-8 entity slices must preserve exact remainder-loop checksum parity.
    for &odd_count in &[65_537u32, 65_543u32] {
        let odd_job = ValidatedSympathyJob::try_from(SympathyJobRequest::AosVsSoa {
            entity_count: odd_count,
            passes: 1,
        })
        .expect("valid odd entity count");
        let odd_summary = arena
            .run_job(103, odd_job, &cfg, &stop, || TEST_ALLOC.snapshot(), |_| {})
            .expect("odd aos/soa run succeeds");
        assert_eq!(odd_summary.baseline.total_ops, u64::from(odd_count));
        assert_eq!(odd_summary.optimized.total_ops, u64::from(odd_count));
        assert_eq!(
            odd_summary.baseline.checksum, odd_summary.optimized.checksum,
            "AoS vs SoA remainder checksum mismatch at entity_count={odd_count}"
        );
        assert_eq!(odd_summary.alloc_bytes_delta, 0);
        assert_eq!(odd_summary.alloc_count_delta, 0);
    }

    // 2. False Sharing: zero allocations inside timed regions (guarded by phase gate)
    //    and non-zero exact counter sum.
    let fs_job = ValidatedSympathyJob::try_from(SympathyJobRequest::FalseSharing {
        threads: 2,
        iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
    })
    .expect("valid fs job");

    let fs_summary = arena
        .run_job(102, fs_job, &cfg, &stop, || TEST_ALLOC.snapshot(), |_| {})
        .expect("false sharing run succeeds");

    assert_eq!(fs_summary.mode, SympathyExperimentMode::FalseSharing);
    assert_eq!(fs_summary.effective_threads, 2);
    assert_eq!(fs_summary.alloc_bytes_delta, 0);
    assert_eq!(fs_summary.alloc_count_delta, 0);
    assert_eq!(fs_summary.baseline.cache_line_util_pct, 50);
    assert_eq!(fs_summary.optimized.cache_line_util_pct, 100);
    assert!(fs_summary.baseline.total_ops > 0);
    assert!(fs_summary.optimized.total_ops > 0);
    assert_eq!(fs_summary.baseline.checksum, fs_summary.baseline.total_ops);
    assert_eq!(
        fs_summary.optimized.checksum,
        fs_summary.optimized.total_ops
    );
    assert!(fs_summary.speedup_x100 > 0);

    validate_server_envelope(&ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 2,
        ts_ms: 2_000,
        msg: ServerMessage::SympathyCompleted(fs_summary),
    })
    .expect("False Sharing summary passes protocol validation");
}

#[test]
fn oracle_4_per_half_timeout_and_cooperative_cancellation() {
    let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let arena = SympathyArena::new().expect("arena constructs");
    let cfg = SympathyRunnerConfig {
        max_worker_threads: 4,
        per_half_timeout_ms: 100,
        progress_interval_ms: 25,
    };

    // 1. Fair per-half timeout cap: Phase A stops near 100 ms and Phase B still executes.
    let heavy_fs = ValidatedSympathyJob::try_from(SympathyJobRequest::FalseSharing {
        threads: 4,
        iterations_per_thread: SYMPATHY_MAX_ITERS_PER_THREAD,
    })
    .expect("valid heavy fs");

    let stop = StopSignal::new();
    let started = Instant::now();
    let ticks = Arc::new(AtomicU64::new(0));
    let ticks_cb = Arc::clone(&ticks);
    let summary = arena
        .run_job(
            201,
            heavy_fs,
            &cfg,
            &stop,
            AllocSnapshot::default,
            move |_tick| {
                ticks_cb.fetch_add(1, Ordering::Relaxed);
            },
        )
        .expect("timed-cap run succeeds");
    let wall = started.elapsed();

    assert!(
        wall.as_millis() < 1_000,
        "per-half 100 ms cap must bound total wall time well under 1s, got {wall:?}"
    );
    assert!(summary.baseline.total_ops > 0);
    assert!(summary.optimized.total_ops > 0);
    assert!(summary.speedup_x100 > 0);
    if summary.baseline.total_ops < SYMPATHY_MAX_ITERS_PER_THREAD * 4 {
        assert_eq!(
            summary.baseline.terminated_reason,
            RunTerminationReason::TimeoutClamped
        );
        assert_eq!(
            summary.terminated_reason,
            RunTerminationReason::TimeoutClamped
        );
    }

    // 2. Pre-cancelled StopSignal exits immediately with Cancelled for both modes.
    let pre_cancelled = StopSignal::new();
    pre_cancelled.cancel();
    let cancel_start = Instant::now();
    let cancelled = arena
        .run_job(
            202,
            heavy_fs,
            &cfg,
            &pre_cancelled,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("pre-cancelled returns summary");
    assert!(cancel_start.elapsed().as_millis() < 100);
    assert_eq!(cancelled.terminated_reason, RunTerminationReason::Cancelled);
    assert_eq!(
        cancelled.baseline.terminated_reason,
        RunTerminationReason::Cancelled
    );
    assert_eq!(
        cancelled.optimized.terminated_reason,
        RunTerminationReason::Cancelled
    );

    let aos_heavy = ValidatedSympathyJob::try_from(SympathyJobRequest::AosVsSoa {
        entity_count: SYMPATHY_MAX_ENTITIES,
        passes: 16,
    })
    .expect("valid heavy aos");
    let cancelled_aos = arena
        .run_job(
            204,
            aos_heavy,
            &cfg,
            &pre_cancelled,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("pre-cancelled aos returns summary");
    assert_eq!(
        cancelled_aos.terminated_reason,
        RunTerminationReason::Cancelled
    );

    // 3. Invalid runner configuration rejected cleanly without panicking.
    let bad_cfg = SympathyRunnerConfig {
        max_worker_threads: 1,
        ..cfg
    };
    assert!(matches!(
        arena.run_job(
            203,
            heavy_fs,
            &bad_cfg,
            &stop,
            AllocSnapshot::default,
            |_| {}
        ),
        Err(SympathyError::InvalidConfig { .. })
    ));
}

#[test]
fn redteam_panic_safety_and_concurrent_arena_exclusion() {
    let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let arena = Arc::new(SympathyArena::new().expect("arena constructs"));

    // 1. CRITICAL-1 regression: on_progress panicking must unwind cleanly without deadlocking
    //    scoped worker threads and must release the arena in_use guard.
    let panic_cfg = SympathyRunnerConfig {
        max_worker_threads: 4,
        per_half_timeout_ms: 500,
        progress_interval_ms: 10,
    };
    let heavy_fs = ValidatedSympathyJob::try_from(SympathyJobRequest::FalseSharing {
        threads: 4,
        iterations_per_thread: SYMPATHY_MAX_ITERS_PER_THREAD,
    })
    .expect("valid heavy fs");

    let stop = StopSignal::new();
    let started = Instant::now();
    let panic_result = catch_unwind(AssertUnwindSafe(|| {
        let _ = arena.run_job(
            301,
            heavy_fs,
            &panic_cfg,
            &stop,
            AllocSnapshot::default,
            |_tick| {
                panic!("simulated on_progress panic");
            },
        );
    }));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "panic unwind must not deadlock scoped worker threads"
    );
    let _ = panic_result;
    let quick_fs = ValidatedSympathyJob::try_from(SympathyJobRequest::FalseSharing {
        threads: 2,
        iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
    })
    .expect("valid quick fs");
    arena
        .run_job(
            302,
            quick_fs,
            &panic_cfg,
            &stop,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("arena remains usable after panic unwind");

    // 2. HIGH-2 regression: concurrent run_job on shared Arc<SympathyArena> fails closed with Busy.
    let active_started = Arc::new(AtomicBool::new(false));
    let active_started_bg = Arc::clone(&active_started);
    let arena_bg = Arc::clone(&arena);
    let bg_stop = Arc::new(StopSignal::new());
    let bg_stop_clone = Arc::clone(&bg_stop);

    let bg_handle = std::thread::spawn(move || {
        let cfg = SympathyRunnerConfig {
            max_worker_threads: 2,
            per_half_timeout_ms: 400,
            progress_interval_ms: 10,
        };
        let _ = arena_bg.run_job(
            303,
            heavy_fs,
            &cfg,
            &bg_stop_clone,
            AllocSnapshot::default,
            move |_| {
                active_started_bg.store(true, Ordering::Release);
            },
        );
    });

    let wait_deadline = Instant::now() + Duration::from_millis(300);
    while !active_started.load(Ordering::Acquire) && Instant::now() < wait_deadline {
        std::thread::sleep(Duration::from_millis(5));
    }

    if active_started.load(Ordering::Acquire) {
        let busy_res = arena.run_job(
            304,
            quick_fs,
            &panic_cfg,
            &stop,
            AllocSnapshot::default,
            |_| {},
        );
        assert_eq!(busy_res, Err(SympathyError::Busy));
    }
    bg_stop.cancel();
    bg_handle.join().expect("background run joins cleanly");
}
