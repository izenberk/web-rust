//! Acceptance oracles (1-7, 9-10), red-team regression tests, and property sweeps for `lab-loadtest`.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use hdrhistogram::Histogram;
use lab_loadtest::{
    HIST_MAX_LATENCY_US, HIST_SIGFIG, LoadArena, LoadTestError, MAX_ARENA_BYTES,
    MAX_OPS_PER_WORKER, MAX_WORKER_THREADS, MIN_PROGRESS_INTERVAL_MS, RunnerConfig, StopSignal,
    extract_percentiles,
};
use protocol_schema::{
    LatencyPercentilesUs, LoadBenchmarkMode, LoadJobRequest, MAX_LOAD_DURATION_MS, MAX_SAFE_JS_INT,
    PROTOCOL_VERSION, RunTerminationReason, ServerEnvelope, ServerMessage, ValidatedLoadJob,
    validate_server_envelope,
};
use telemetry_alloc::AllocSnapshot;

fn shared_arena() -> &'static LoadArena {
    static ARENA: OnceLock<LoadArena> = OnceLock::new();
    ARENA.get_or_init(|| LoadArena::new().expect("LoadArena::new must succeed"))
}

fn make_job(
    mode: LoadBenchmarkMode,
    concurrency: u16,
    duration_ms: u32,
    payload_bytes: u16,
) -> ValidatedLoadJob {
    ValidatedLoadJob::try_from(LoadJobRequest {
        mode,
        concurrency,
        duration_ms,
        payload_bytes,
    })
    .expect("valid LoadJobRequest")
}

fn assert_monotonic(l: &LatencyPercentilesUs) {
    assert!(l.p50_us <= l.p95_us, "p50 > p95: {l:?}");
    assert!(l.p95_us <= l.p99_us, "p95 > p99: {l:?}");
    assert!(l.p99_us <= l.p999_us, "p99 > p999: {l:?}");
    assert!(l.p999_us <= l.max_us, "p999 > max: {l:?}");
    assert!(l.max_us <= HIST_MAX_LATENCY_US, "max > cap: {l:?}");
}

fn assert_valid_server_message(msg: ServerMessage) {
    let env = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_000,
        msg,
    };
    validate_server_envelope(&env).expect("emitted DTO must satisfy protocol-schema validation");
}

#[test]
fn oracle_1_arena_budget_and_exhaustive_tier_mapping() {
    let arena = shared_arena();
    let bytes = arena.allocated_bytes();
    assert!(bytes > 0);
    assert!(bytes <= MAX_ARENA_BYTES);
    assert!(
        bytes < 8 * 1024 * 1024,
        "expected ~2.5 MiB arena footprint, got {bytes} bytes"
    );

    assert_eq!(LoadArena::tier_size_for(64), 64);
    assert_eq!(LoadArena::tier_size_for(65), 128);
    assert_eq!(LoadArena::tier_size_for(128), 128);
    assert_eq!(LoadArena::tier_size_for(1_000), 1_024);
    assert_eq!(LoadArena::tier_size_for(2_049), 4_096);
    assert_eq!(LoadArena::tier_size_for(4_096), 4_096);

    // Exhaustive property check across every possible u16 input.
    let valid_tiers = [64u16, 128, 256, 512, 1_024, 2_048, 4_096];
    let mut prev = 0u16;
    for x in 0..=u16::MAX {
        let tier = LoadArena::tier_size_for(x);
        assert!(
            valid_tiers.contains(&tier),
            "unexpected tier {tier} for input {x}"
        );
        assert!(tier >= prev, "tier_size_for not monotonic at {x}");
        assert!(tier >= x.clamp(64, 4_096));
        prev = tier;
    }
}

#[test]
fn oracle_2_all_five_modes_smoke_and_wire_contract_parity() {
    let arena = shared_arena();
    let modes = [
        LoadBenchmarkMode::ContentionMutex,
        LoadBenchmarkMode::ContentionRwLock,
        LoadBenchmarkMode::ContentionLockFree,
        LoadBenchmarkMode::SerializationJson,
        LoadBenchmarkMode::SerializationRkyv,
    ];

    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };

    for (idx, mode) in modes.into_iter().enumerate() {
        let job = make_job(mode, 2, 250, 512);
        let stop = StopSignal::new();
        let mut ticks = Vec::new();

        let summary = arena
            .run_job(
                (idx as u64) + 1,
                job,
                &config,
                &stop,
                AllocSnapshot::default,
                |tick| ticks.push(tick),
            )
            .expect("mode run must succeed");

        assert_eq!(summary.mode, mode);
        assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);
        assert!(summary.total_ops > 0, "mode {mode:?} executed 0 ops");
        assert!(summary.elapsed_ms <= MAX_LOAD_DURATION_MS);
        assert_monotonic(&summary.latency);

        for tick in ticks {
            assert_monotonic(&tick.latency);
            assert_valid_server_message(ServerMessage::LoadProgress(tick));
        }
        assert_valid_server_message(ServerMessage::LoadCompleted(summary));
    }
}

#[test]
fn oracle_3_config_and_job_id_validation_gate() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::ContentionLockFree, 1, 250, 64);
    let stop = StopSignal::new();

    let invalid_configs = [
        (
            "max_worker_threads",
            RunnerConfig {
                max_worker_threads: 0,
                ..RunnerConfig::default()
            },
        ),
        (
            "max_worker_threads",
            RunnerConfig {
                max_worker_threads: MAX_WORKER_THREADS + 1,
                ..RunnerConfig::default()
            },
        ),
        (
            "hard_timeout_ms",
            RunnerConfig {
                hard_timeout_ms: 0,
                ..RunnerConfig::default()
            },
        ),
        (
            "hard_timeout_ms",
            RunnerConfig {
                hard_timeout_ms: MAX_LOAD_DURATION_MS + 1,
                ..RunnerConfig::default()
            },
        ),
        (
            "progress_interval_ms",
            RunnerConfig {
                progress_interval_ms: MIN_PROGRESS_INTERVAL_MS - 1,
                ..RunnerConfig::default()
            },
        ),
        (
            "progress_interval_ms",
            RunnerConfig {
                progress_interval_ms: u64::from(MAX_LOAD_DURATION_MS) + 1,
                ..RunnerConfig::default()
            },
        ),
        (
            "max_ops_per_worker",
            RunnerConfig {
                max_ops_per_worker: 0,
                ..RunnerConfig::default()
            },
        ),
        (
            "max_ops_per_worker",
            RunnerConfig {
                max_ops_per_worker: MAX_OPS_PER_WORKER + 1,
                ..RunnerConfig::default()
            },
        ),
    ];

    for (expected_field, cfg) in invalid_configs {
        let mut called = false;
        let err = arena
            .run_job(
                1,
                job,
                &cfg,
                &stop,
                || {
                    panic!("alloc_snapshot must not be called on invalid config");
                },
                |_| {
                    called = true;
                },
            )
            .expect_err("invalid config must fail");
        assert!(!called);
        match err {
            LoadTestError::InvalidConfig { field, .. } => assert_eq!(field, expected_field),
            other => panic!("expected InvalidConfig({expected_field}), got {other:?}"),
        }
    }

    let err = arena
        .run_job(
            MAX_SAFE_JS_INT + 1,
            job,
            &RunnerConfig::default(),
            &stop,
            || panic!("alloc_snapshot must not be called on invalid job_id"),
            |_| panic!("on_progress must not be called on invalid job_id"),
        )
        .expect_err("unsafe job_id must fail");
    assert_eq!(
        err,
        LoadTestError::InvalidJobId {
            job_id: MAX_SAFE_JS_INT + 1
        }
    );
}

#[test]
fn oracle_4_thread_cap_and_concurrency_min_clamping() {
    let arena = shared_arena();
    let stop = StopSignal::new();

    // Case A: concurrency (64) > max_worker_threads (2) -> spawns exactly 2 threads.
    let job_high = make_job(LoadBenchmarkMode::ContentionLockFree, 64, 250, 1_000);
    let config_cap2 = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 2_000,
    };
    let summary_a = arena
        .run_job(
            42,
            job_high,
            &config_cap2,
            &stop,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("clamped concurrency job must succeed");
    assert_eq!(summary_a.total_ops, 4_000);
    assert_eq!(summary_a.terminated_reason, RunTerminationReason::Completed);

    // Case B: concurrency (1) < max_worker_threads (4) -> spawns exactly 1 thread.
    let job_low = make_job(LoadBenchmarkMode::ContentionLockFree, 1, 250, 64);
    let config_cap4 = RunnerConfig {
        max_worker_threads: 4,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 500,
    };
    let summary_b = arena
        .run_job(
            43,
            job_low,
            &config_cap4,
            &stop,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("single-worker job must succeed");
    assert_eq!(summary_b.total_ops, 500);
    assert_eq!(summary_b.terminated_reason, RunTerminationReason::Completed);
}

#[test]
fn oracle_5_cooperative_cancellation_stops_within_500ms() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::ContentionMutex, 2, 5_000, 256);
    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 50,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let stop = Arc::new(StopSignal::new());
    let stop_clone = Arc::clone(&stop);

    let killer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        stop_clone.cancel();
    });

    let started = Instant::now();
    let summary = arena
        .run_job(55, job, &config, &stop, AllocSnapshot::default, |_| {})
        .expect("cancelled job must return partial stats");
    let wall = started.elapsed();
    killer.join().expect("killer thread join");

    assert_eq!(summary.terminated_reason, RunTerminationReason::Cancelled);
    assert!(summary.total_ops > 0);
    assert!(
        wall < Duration::from_millis(500),
        "cancellation exceeded 500 ms oracle: {wall:?}"
    );
    assert_monotonic(&summary.latency);
    assert_valid_server_message(ServerMessage::LoadCompleted(summary));
}

#[test]
fn oracle_6_hard_timeout_clamping_internal_and_external_within_500ms() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::SerializationRkyv, 2, 5_000, 1_024);

    // Case A: internal RunnerConfig::hard_timeout_ms < job.duration_ms()
    let config_short = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: 120,
        progress_interval_ms: 50,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let stop_a = StopSignal::new();
    let start_a = Instant::now();
    let summary_a = arena
        .run_job(
            61,
            job,
            &config_short,
            &stop_a,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("short hard_timeout must return partial stats");
    let wall_a = start_a.elapsed();
    assert_eq!(
        summary_a.terminated_reason,
        RunTerminationReason::TimeoutClamped
    );
    assert!(
        wall_a < Duration::from_millis(500),
        "internal hard_timeout exceeded 500 ms: {wall_a:?}"
    );
    assert!(summary_a.elapsed_ms <= MAX_LOAD_DURATION_MS);
    assert!(summary_a.total_ops > 0);
    assert_monotonic(&summary_a.latency);
    assert_valid_server_message(ServerMessage::LoadCompleted(summary_a));

    // Case B: external stop.trigger_timeout()
    let config_full = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 50,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let stop_b = Arc::new(StopSignal::new());
    let stop_b_clone = Arc::clone(&stop_b);
    let timer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        stop_b_clone.trigger_timeout();
    });
    let start_b = Instant::now();
    let summary_b = arena
        .run_job(
            62,
            job,
            &config_full,
            &stop_b,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("triggered timeout must return partial stats");
    let wall_b = start_b.elapsed();
    timer.join().expect("timer thread join");

    assert_eq!(
        summary_b.terminated_reason,
        RunTerminationReason::TimeoutClamped
    );
    assert!(
        wall_b < Duration::from_millis(500),
        "external trigger_timeout exceeded 500 ms: {wall_b:?}"
    );
    assert!(summary_b.elapsed_ms <= MAX_LOAD_DURATION_MS);
    assert!(summary_b.total_ops > 0);
    assert_monotonic(&summary_b.latency);
    assert_valid_server_message(ServerMessage::LoadCompleted(summary_b));
}

#[test]
fn oracle_7_live_progress_ticks_are_nonzero_and_monotonic() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::ContentionRwLock, 2, 600, 256);
    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let stop = StopSignal::new();
    let mut ticks = Vec::new();

    let summary = arena
        .run_job(70, job, &config, &stop, AllocSnapshot::default, |tick| {
            ticks.push(tick);
        })
        .expect("progress tick run must succeed");

    assert!(
        ticks.len() >= 2,
        "expected >= 2 progress ticks over 600ms @ 100ms interval, got {}",
        ticks.len()
    );

    // Sub-interval flush ensures Tick #1 is already populated (no phase-lag zero tick).
    assert!(
        ticks[0].total_ops > 0 && ticks[0].ops_per_sec > 0,
        "first live progress tick must be populated: {:?}",
        ticks[0]
    );

    let mut prev_elapsed = 0u32;
    let mut prev_ops = 0u64;
    for tick in &ticks {
        assert_eq!(tick.job_id, 70);
        assert_eq!(tick.mode, LoadBenchmarkMode::ContentionRwLock);
        assert!(tick.elapsed_ms >= prev_elapsed);
        assert!(tick.total_ops >= prev_ops);
        assert_monotonic(&tick.latency);
        assert_valid_server_message(ServerMessage::LoadProgress(tick.clone()));
        prev_elapsed = tick.elapsed_ms;
        prev_ops = tick.total_ops;
    }

    assert!(summary.total_ops >= prev_ops);
    assert_valid_server_message(ServerMessage::LoadCompleted(summary));

    // Also verify default 200ms interval on a 250ms SerializationJson 4096B run populates Tick #1.
    let short_job = make_job(LoadBenchmarkMode::SerializationJson, 2, 250, 4_096);
    let short_cfg = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 200,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let mut short_ticks = Vec::new();
    let _ = arena
        .run_job(
            71,
            short_job,
            &short_cfg,
            &stop,
            AllocSnapshot::default,
            |tick| short_ticks.push(tick),
        )
        .expect("250ms 4096B JSON run must succeed");
    if let Some(first) = short_ticks.first() {
        assert!(
            first.total_ops > 0 && first.ops_per_sec > 0,
            "250ms @ 200ms Tick #1 must be non-zero: {first:?}"
        );
    }
}

#[test]
fn oracle_9_iteration_ceiling_including_single_op() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::ContentionLockFree, 2, 5_000, 64);
    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 500,
    };
    let stop = StopSignal::new();

    let summary = arena
        .run_job(90, job, &config, &stop, AllocSnapshot::default, |_| {})
        .expect("iteration ceiling run must succeed");
    assert_eq!(summary.total_ops, 1_000);
    assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);

    // Boundary: max_ops_per_worker = 1 (below YIELD_EVERY_N_OPS) exercises final flush.
    let config_one = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 1,
    };
    let summary_one = arena
        .run_job(91, job, &config_one, &stop, AllocSnapshot::default, |_| {})
        .expect("1-op run must succeed");
    assert_eq!(summary_one.total_ops, 2);
    assert_eq!(
        summary_one.terminated_reason,
        RunTerminationReason::Completed
    );
}

#[test]
fn oracle_10_histogram_edge_cases_and_property_sweep() {
    let make_hist =
        || Histogram::<u64>::new_with_bounds(1, HIST_MAX_LATENCY_US, HIST_SIGFIG).unwrap();

    // 1. Empty histogram
    let empty = make_hist();
    assert_eq!(
        extract_percentiles(&empty),
        LatencyPercentilesUs {
            p50_us: 0,
            p95_us: 0,
            p99_us: 0,
            p999_us: 0,
            max_us: 0,
        }
    );

    // 2. Single value 0
    let mut zero = make_hist();
    zero.saturating_record(0);
    assert_monotonic(&extract_percentiles(&zero));

    // 3. Single value at upper bound + u64::MAX saturation
    let mut upper = make_hist();
    upper.saturating_record(HIST_MAX_LATENCY_US);
    upper.saturating_record(u64::MAX);
    let p_upper = extract_percentiles(&upper);
    assert_monotonic(&p_upper);
    assert_eq!(p_upper.max_us, HIST_MAX_LATENCY_US);

    // 4. Deterministic property sweep over 128 randomized skewed/bimodal distributions.
    let mut rng_state: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let mut next_u64 = || {
        rng_state = rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };

    for trial in 0..128u64 {
        let mut hist = make_hist();
        let count = (next_u64() % 2_000) + 1;
        for _ in 0..count {
            let sample = match next_u64() % 5 {
                0 => 0,
                1 => next_u64() % 1_000,
                2 => next_u64() % (HIST_MAX_LATENCY_US + 1),
                3 => HIST_MAX_LATENCY_US,
                _ => next_u64(), // tests saturating clamp above HIST_MAX_LATENCY_US
            };
            hist.saturating_record(sample);
        }
        let p = extract_percentiles(&hist);
        assert_monotonic(&p);
        assert_valid_server_message(ServerMessage::LoadProgress(
            protocol_schema::LoadProgressTick {
                job_id: trial,
                mode: LoadBenchmarkMode::ContentionMutex,
                elapsed_ms: 100,
                total_ops: count,
                ops_per_sec: count * 10,
                latency: p,
            },
        ));
    }
}

#[test]
fn pre_stopped_signal_and_termination_precedence() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::SerializationRkyv, 2, 5_000, 1_024);
    let cfg = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: 100, // shorter than job.duration_ms()
        progress_interval_ms: 50,
        max_ops_per_worker: 10_000,
    };

    // Pre-cancelled takes precedence over both trigger_timeout() and hard_timeout_ms < duration_ms.
    let stop_both = StopSignal::new();
    stop_both.trigger_timeout();
    stop_both.cancel();
    let summary_cancel = arena
        .run_job(
            0,
            job,
            &cfg,
            &stop_both,
            || panic!("pre-stopped fast path must not call alloc_snapshot"),
            |_| panic!("pre-stopped fast path must not emit progress"),
        )
        .expect("pre-cancelled must succeed");
    assert_eq!(summary_cancel.total_ops, 0);
    assert_eq!(summary_cancel.elapsed_ms, 0);
    assert_eq!(
        summary_cancel.terminated_reason,
        RunTerminationReason::Cancelled
    );
    assert_valid_server_message(ServerMessage::LoadCompleted(summary_cancel));

    // Pre-timed-out returns TimeoutClamped with 0 ops.
    let stop_timeout = StopSignal::new();
    stop_timeout.trigger_timeout();
    let summary_timeout = arena
        .run_job(
            MAX_SAFE_JS_INT,
            job,
            &cfg,
            &stop_timeout,
            || panic!("pre-stopped fast path must not call alloc_snapshot"),
            |_| panic!("pre-stopped fast path must not emit progress"),
        )
        .expect("pre-timed-out must succeed");
    assert_eq!(summary_timeout.total_ops, 0);
    assert_eq!(
        summary_timeout.terminated_reason,
        RunTerminationReason::TimeoutClamped
    );
    assert_valid_server_message(ServerMessage::LoadCompleted(summary_timeout));
}

#[test]
fn all_seven_tiers_and_non_power_of_two_payloads_execute_cleanly() {
    let arena = shared_arena();
    let stop = StopSignal::new();
    let cfg = RunnerConfig {
        max_worker_threads: 1,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 20,
    };

    let sizes = [64u16, 65, 128, 256, 512, 1_000, 1_024, 2_048, 4_095, 4_096];
    for size in sizes {
        for mode in [
            LoadBenchmarkMode::SerializationJson,
            LoadBenchmarkMode::SerializationRkyv,
        ] {
            let job = make_job(mode, 1, 250, size);
            let summary = arena
                .run_job(100, job, &cfg, &stop, AllocSnapshot::default, |_| {})
                .expect("tier run must succeed");
            assert_eq!(summary.total_ops, 20);
            assert_valid_server_message(ServerMessage::LoadCompleted(summary));
        }
    }
}

#[test]
fn extreme_alloc_deltas_and_min_timeout_clamp_to_valid_wire_envelope() {
    let arena = shared_arena();
    let stop = StopSignal::new();
    let job = make_job(LoadBenchmarkMode::ContentionLockFree, 1, 250, 64);

    // Minimum allowed hard_timeout_ms = 1 exercises elapsed_ms == 0 / very short runs.
    let cfg = RunnerConfig {
        max_worker_threads: 1,
        hard_timeout_ms: 1,
        progress_interval_ms: 10,
        max_ops_per_worker: 50,
    };

    let call = std::cell::Cell::new(0u8);
    let summary = arena
        .run_job(
            1,
            job,
            &cfg,
            &stop,
            || {
                let n = call.get();
                call.set(n + 1);
                if n == 0 {
                    AllocSnapshot {
                        heap_in_use_bytes: 0,
                        total_alloc_ops: 0,
                        ..AllocSnapshot::default()
                    }
                } else {
                    AllocSnapshot {
                        heap_in_use_bytes: u64::MAX,
                        total_alloc_ops: u64::MAX,
                        ..AllocSnapshot::default()
                    }
                }
            },
            |_| {},
        )
        .expect("extreme alloc snapshots must clamp safely");

    assert_eq!(summary.alloc_bytes_delta, MAX_SAFE_JS_INT as i64);
    assert_eq!(summary.alloc_count_delta, MAX_SAFE_JS_INT);
    assert_eq!(
        summary.terminated_reason,
        RunTerminationReason::TimeoutClamped
    );
    assert_valid_server_message(ServerMessage::LoadCompleted(summary));
}

#[test]
fn panic_in_progress_callback_does_not_deadlock_and_arena_remains_reusable() {
    let arena = shared_arena();
    let job = make_job(LoadBenchmarkMode::ContentionLockFree, 2, 1_000, 64);
    let config = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 20,
        max_ops_per_worker: MAX_OPS_PER_WORKER,
    };
    let stop = StopSignal::new();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = arena.run_job(99, job, &config, &stop, AllocSnapshot::default, |_| {
            panic!("simulated caller callback panic");
        });
    }));
    assert!(result.is_err(), "expected panic to unwind cleanly");

    // Arena must remain fully operational on subsequent runs.
    let followup_cfg = RunnerConfig {
        max_worker_threads: 2,
        hard_timeout_ms: MAX_LOAD_DURATION_MS,
        progress_interval_ms: 100,
        max_ops_per_worker: 100,
    };
    let summary = arena
        .run_job(
            100,
            job,
            &followup_cfg,
            &stop,
            AllocSnapshot::default,
            |_| {},
        )
        .expect("arena must remain reusable after callback unwind");
    assert_eq!(summary.total_ops, 200);
}
