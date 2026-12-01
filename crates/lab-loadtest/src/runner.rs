//! Scoped multi-threaded benchmark runner with cooperative yields and panic-safe barriers.

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hdrhistogram::Histogram;
use protocol_schema::{
    BenchPayload, LatencyPercentilesUs, LoadBenchmarkMode, LoadProgressTick, LoadRunSummary,
    MAX_LOAD_DURATION_MS, MAX_SAFE_JS_INT, RunTerminationReason, ValidatedLoadJob,
    access_bench_payload,
};
use telemetry_alloc::AllocSnapshot;

use crate::arena::{ContentionTargets, LoadArena, PayloadTier};
use crate::config::{RunnerConfig, StopSignal};
use crate::error::LoadTestError;
use crate::histogram::{compute_ops_per_sec, extract_percentiles, new_fixed_histogram};
use crate::{
    CONTENTION_OPS_PER_UNIT, CONTENTION_READ_PERCENT, CONTENTION_SLOTS, HIST_MAX_LATENCY_US,
    PAYLOADS_PER_TIER, YIELD_EVERY_N_OPS,
};

const MIN_FLUSH_INTERVAL_MS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RunPhase {
    Setup,
    Running,
    Exiting,
}

struct PhaseState {
    phase: RunPhase,
    ready_workers: usize,
    finished_workers: usize,
    run_start: Option<Instant>,
    deadline: Option<Instant>,
    aborted: bool,
}

struct SharedAccumulator {
    hist: Histogram<u64>,
    total_ops: u64,
}

/// RAII guard ensuring worker threads are always woken and stopped if the coordinator
/// unwinds (e.g., if a caller-supplied `on_progress` closure panics).
struct AbortOnDrop<'a> {
    phase_lock: &'a Mutex<PhaseState>,
    phase_cvar: &'a Condvar,
    internal_abort: &'a AtomicBool,
    armed: bool,
}

impl AbortOnDrop<'_> {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for AbortOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.internal_abort.store(true, Ordering::Release);
            let mut state = lock_unpoisoned(self.phase_lock);
            state.aborted = true;
            state.phase = RunPhase::Exiting;
            self.phase_cvar.notify_all();
        }
    }
}

/// Symmetric RAII guard inside each worker thread so an unexpected worker unwind
/// (e.g. OOM in `serde_json` or allocator hook) wakes the coordinator and sibling
/// workers instead of permanently wedging the active Load Arena slot.
struct WorkerFinishGuard<'a> {
    phase_lock: &'a Mutex<PhaseState>,
    phase_cvar: &'a Condvar,
    internal_abort: &'a AtomicBool,
    marked_ready: bool,
    marked_finished: bool,
    armed: bool,
}

impl WorkerFinishGuard<'_> {
    fn mark_ready(&mut self) {
        self.marked_ready = true;
    }

    fn mark_finished_and_disarm(&mut self) {
        self.marked_finished = true;
        self.armed = false;
    }
}

impl Drop for WorkerFinishGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.internal_abort.store(true, Ordering::Release);
            let mut state = lock_unpoisoned(self.phase_lock);
            if !self.marked_ready {
                state.ready_workers += 1;
            }
            if !self.marked_finished {
                state.finished_workers += 1;
            }
            state.aborted = true;
            state.phase = RunPhase::Exiting;
            self.phase_cvar.notify_all();
        }
    }
}

/// Fast, zero-dependency SplitMix64 PRNG for deterministic per-worker slot selection.
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl LoadArena {
    /// Synchronously executes a single Load Arena benchmark job against the pre-allocated arena.
    ///
    /// - Validates `job_id` and `config` before allocating histograms or spawning threads.
    /// - Fast-paths already-stopped [`StopSignal`]s with zero allocations and zero thread spawns.
    /// - Spawns `min(job.concurrency(), config.max_worker_threads)` scoped OS worker threads via
    ///   fallible `Builder::spawn_scoped`.
    /// - Isolates thread spawn/join and histogram allocation outside the `alloc_snapshot` window.
    /// - Invokes `alloc_snapshot` and `on_progress` exclusively on the calling coordinator thread.
    pub fn run_job<S, P>(
        &self,
        job_id: u64,
        job: ValidatedLoadJob,
        config: &RunnerConfig,
        stop: &StopSignal,
        alloc_snapshot: S,
        mut on_progress: P,
    ) -> Result<LoadRunSummary, LoadTestError>
    where
        S: Fn() -> AllocSnapshot,
        P: FnMut(LoadProgressTick),
    {
        if job_id > MAX_SAFE_JS_INT {
            return Err(LoadTestError::InvalidJobId { job_id });
        }
        config.validate()?;

        // Fast-path pre-stopped signals with zero histogram allocation and zero thread spawns.
        let pre_cancelled = stop.is_cancelled();
        let pre_timed_out = stop.is_timed_out();
        if pre_cancelled || pre_timed_out {
            return Ok(LoadRunSummary {
                job_id,
                mode: job.mode(),
                elapsed_ms: 0,
                terminated_reason: if pre_cancelled {
                    RunTerminationReason::Cancelled
                } else {
                    RunTerminationReason::TimeoutClamped
                },
                total_ops: 0,
                ops_per_sec: 0,
                latency: LatencyPercentilesUs {
                    p50_us: 0,
                    p95_us: 0,
                    p99_us: 0,
                    p999_us: 0,
                    max_us: 0,
                },
                alloc_bytes_delta: 0,
                alloc_count_delta: 0,
            });
        }

        let tier = self
            .tier_for(job.payload_bytes())
            .ok_or(LoadTestError::ArenaInitFailed)?;

        let effective_threads = usize::from(job.concurrency()).min(config.max_worker_threads);
        let effective_duration_ms = job.duration_ms().min(config.hard_timeout_ms);
        let progress_interval = Duration::from_millis(config.progress_interval_ms);
        let flush_interval =
            (progress_interval / 2).max(Duration::from_millis(MIN_FLUSH_INTERVAL_MS));

        // Pre-allocate all fixed-bound histograms BEFORE taking the start allocation snapshot,
        // and keep them alive until AFTER taking the end snapshot.
        let mut worker_hists = Vec::with_capacity(effective_threads);
        for _ in 0..effective_threads {
            worker_hists.push(new_fixed_histogram()?);
        }
        let shared = Mutex::new(SharedAccumulator {
            hist: new_fixed_histogram()?,
            total_ops: 0,
        });

        let phase_lock = Mutex::new(PhaseState {
            phase: RunPhase::Setup,
            ready_workers: 0,
            finished_workers: 0,
            run_start: None,
            deadline: None,
            aborted: false,
        });
        let phase_cvar = Condvar::new();
        let internal_abort = AtomicBool::new(false);
        let integrity_failed = AtomicBool::new(false);

        let scope_result: Result<
            (AllocSnapshot, AllocSnapshot, Duration, bool, bool),
            LoadTestError,
        > = std::thread::scope(|scope| {
            let mut abort_guard = AbortOnDrop {
                phase_lock: &phase_lock,
                phase_cvar: &phase_cvar,
                internal_abort: &internal_abort,
                armed: true,
            };

            // Pre-allocate join handle storage before `start_alloc` so we can explicitly
            // `pthread_join` every worker after `end_alloc`, guaranteeing OS thread teardown
            // never bleeds deallocations into a subsequent run on 1-core hosts.
            let mut handles = Vec::with_capacity(effective_threads);

            for (worker_idx, mut local_hist) in worker_hists.into_iter().enumerate() {
                let mode = job.mode();
                let max_ops = config.max_ops_per_worker;
                let contention = &self.contention;
                let phase_lock_ref = &phase_lock;
                let phase_cvar_ref = &phase_cvar;
                let shared_ref = &shared;
                let internal_abort_ref = &internal_abort;
                let integrity_failed_ref = &integrity_failed;

                let spawn_res = std::thread::Builder::new().spawn_scoped(scope, move || {
                    let mut finish_guard = WorkerFinishGuard {
                        phase_lock: phase_lock_ref,
                        phase_cvar: phase_cvar_ref,
                        internal_abort: internal_abort_ref,
                        marked_ready: false,
                        marked_finished: false,
                        armed: true,
                    };

                    let timing = {
                        let mut state = lock_unpoisoned(phase_lock_ref);
                        state.ready_workers += 1;
                        finish_guard.mark_ready();
                        phase_cvar_ref.notify_all();
                        while state.phase == RunPhase::Setup && !state.aborted {
                            state = wait_unpoisoned(phase_cvar_ref, state);
                        }
                        if state.aborted {
                            state.finished_workers += 1;
                            finish_guard.mark_finished_and_disarm();
                            phase_cvar_ref.notify_all();
                            return;
                        }
                        state.run_start.zip(state.deadline)
                    };

                    if let Some((run_start, deadline)) = timing {
                        run_worker_loop(
                            WorkerContext {
                                job_id,
                                worker_idx,
                                mode,
                                max_ops,
                                run_start,
                                deadline,
                                flush_interval,
                                tier,
                                contention,
                                stop,
                                internal_abort: internal_abort_ref,
                                integrity_failed: integrity_failed_ref,
                                shared: shared_ref,
                            },
                            &mut local_hist,
                        );
                    }

                    // Signal completion and hold thread alive until coordinator captures `end_alloc`,
                    // preventing thread-teardown deallocations from leaking into `alloc_bytes_delta`.
                    let mut state = lock_unpoisoned(phase_lock_ref);
                    state.finished_workers += 1;
                    finish_guard.mark_finished_and_disarm();
                    phase_cvar_ref.notify_all();
                    while state.phase < RunPhase::Exiting && !state.aborted {
                        state = wait_unpoisoned(phase_cvar_ref, state);
                    }
                    // Keep `local_hist` alive until after `end_alloc` is captured.
                    drop(local_hist);
                });

                match spawn_res {
                    Ok(handle) => handles.push(handle),
                    Err(_) => {
                        internal_abort.store(true, Ordering::Release);
                        let mut state = lock_unpoisoned(&phase_lock);
                        state.aborted = true;
                        state.phase = RunPhase::Exiting;
                        phase_cvar.notify_all();
                        drop(state);
                        abort_guard.disarm();
                        for handle in handles {
                            let _ = handle.join();
                        }
                        return Err(LoadTestError::ThreadSpawnFailed);
                    }
                }
            }

            // Coordinator Step 1: wait until every worker thread is spawned and parked at Setup.
            let (start_alloc, run_start, aborted_in_setup) = {
                let mut state = lock_unpoisoned(&phase_lock);
                while state.ready_workers < effective_threads && !state.aborted {
                    state = wait_unpoisoned(&phase_cvar, state);
                }
                if state.aborted {
                    state.phase = RunPhase::Exiting;
                    phase_cvar.notify_all();
                    (AllocSnapshot::default(), Instant::now(), true)
                } else {
                    let start_alloc = alloc_snapshot();
                    let run_start = Instant::now();
                    state.run_start = Some(run_start);
                    state.deadline =
                        Some(run_start + Duration::from_millis(u64::from(effective_duration_ms)));
                    state.phase = RunPhase::Running;
                    phase_cvar.notify_all();
                    (start_alloc, run_start, false)
                }
            };

            if aborted_in_setup {
                abort_guard.disarm();
                join_all_or_resume_panic(handles);
                return Ok((start_alloc, start_alloc, Duration::ZERO, false, false));
            }

            // Coordinator Step 2: stream live progress ticks while workers are active.
            let mut next_tick_at = run_start + progress_interval;
            loop {
                let now = Instant::now();
                let wait_dur = next_tick_at.saturating_duration_since(now);
                let done = {
                    let mut state = lock_unpoisoned(&phase_lock);
                    if state.finished_workers < effective_threads
                        && !state.aborted
                        && !wait_dur.is_zero()
                    {
                        let (guard, _) = wait_timeout_unpoisoned(&phase_cvar, state, wait_dur);
                        state = guard;
                    }
                    state.finished_workers >= effective_threads || state.aborted
                };

                if done {
                    break;
                }

                if Instant::now() >= next_tick_at {
                    let elapsed_ms = clamp_elapsed_ms(run_start.elapsed());
                    let (total_ops, latency) = {
                        let acc = lock_unpoisoned(&shared);
                        (
                            acc.total_ops.min(MAX_SAFE_JS_INT),
                            extract_percentiles(&acc.hist),
                        )
                    };
                    let ops_per_sec = compute_ops_per_sec(total_ops, elapsed_ms);
                    on_progress(LoadProgressTick {
                        job_id,
                        mode: job.mode(),
                        elapsed_ms,
                        total_ops,
                        ops_per_sec,
                        latency,
                    });
                    // Space next tick strictly AFTER callback returns so slow callbacks
                    // cannot trigger back-to-back zero-wait tick bursts.
                    next_tick_at = Instant::now() + progress_interval;
                }
            }

            // Coordinator Step 3: capture end allocation snapshot, elapsed wall-clock,
            // and stop classification BEFORE releasing workers to exit/join.
            let end_alloc = alloc_snapshot();
            let raw_elapsed = run_start.elapsed();
            let was_cancelled = stop.is_cancelled();
            let was_timed_out = stop.is_timed_out();
            {
                let mut state = lock_unpoisoned(&phase_lock);
                state.phase = RunPhase::Exiting;
                phase_cvar.notify_all();
            }
            abort_guard.disarm();

            // Explicitly `pthread_join` every worker so all thread-exit deallocations
            // complete strictly before `run_job` returns.
            join_all_or_resume_panic(handles);

            Ok((
                start_alloc,
                end_alloc,
                raw_elapsed,
                was_cancelled,
                was_timed_out,
            ))
        });

        let (start_alloc, end_alloc, raw_elapsed, was_cancelled, was_timed_out) = scope_result?;

        if integrity_failed.load(Ordering::Acquire) {
            return Err(LoadTestError::BenchmarkIntegrityFailed);
        }

        let elapsed_ms = clamp_elapsed_ms(raw_elapsed);
        let (total_ops, latency) = {
            let acc = lock_unpoisoned(&shared);
            (
                acc.total_ops.min(MAX_SAFE_JS_INT),
                extract_percentiles(&acc.hist),
            )
        };
        let ops_per_sec = compute_ops_per_sec(total_ops, elapsed_ms);

        let delta = end_alloc.run_delta_since(start_alloc);
        let max_safe_i64 = MAX_SAFE_JS_INT as i64;
        let alloc_bytes_delta = delta.alloc_bytes_delta.clamp(-max_safe_i64, max_safe_i64);
        let alloc_count_delta = delta.alloc_count_delta.min(MAX_SAFE_JS_INT);

        let terminated_reason = if was_cancelled {
            RunTerminationReason::Cancelled
        } else if was_timed_out || config.hard_timeout_ms < job.duration_ms() {
            RunTerminationReason::TimeoutClamped
        } else {
            RunTerminationReason::Completed
        };

        Ok(LoadRunSummary {
            job_id,
            mode: job.mode(),
            elapsed_ms,
            terminated_reason,
            total_ops,
            ops_per_sec,
            latency,
            alloc_bytes_delta,
            alloc_count_delta,
        })
    }
}

struct WorkerContext<'a> {
    job_id: u64,
    worker_idx: usize,
    mode: LoadBenchmarkMode,
    max_ops: u64,
    run_start: Instant,
    deadline: Instant,
    flush_interval: Duration,
    tier: &'a PayloadTier,
    contention: &'a ContentionTargets,
    stop: &'a StopSignal,
    internal_abort: &'a AtomicBool,
    integrity_failed: &'a AtomicBool,
    shared: &'a Mutex<SharedAccumulator>,
}

fn run_worker_loop(ctx: WorkerContext<'_>, local_hist: &mut Histogram<u64>) {
    let seed = ctx.job_id.wrapping_mul(0x517C_C1B7_2722_0A95).wrapping_add(
        (ctx.worker_idx as u64)
            .wrapping_add(1)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15),
    );
    let mut rng = SplitMix64::new(seed);
    let mut worker_ops: u64 = 0;
    let mut unflushed_ops: u64 = 0;
    let mut next_flush_at = ctx.run_start + ctx.flush_interval;

    while worker_ops < ctx.max_ops {
        if ctx.stop.is_stopped() || ctx.internal_abort.load(Ordering::Relaxed) {
            break;
        }

        let op_start = Instant::now();
        if op_start >= ctx.deadline {
            break;
        }

        let op_ok = execute_single_op(ctx.mode, ctx.contention, ctx.tier, &mut rng);
        let op_end = Instant::now();
        let op_us = op_end
            .saturating_duration_since(op_start)
            .as_micros()
            .min(u128::from(HIST_MAX_LATENCY_US)) as u64;

        if !op_ok {
            ctx.integrity_failed.store(true, Ordering::Release);
            ctx.internal_abort.store(true, Ordering::Release);
            break;
        }

        local_hist.saturating_record(op_us);
        worker_ops += 1;
        unflushed_ops += 1;

        if op_end >= next_flush_at {
            flush_to_shared(ctx.shared, local_hist, &mut unflushed_ops);
            next_flush_at = op_end + ctx.flush_interval;
        }

        if worker_ops.is_multiple_of(YIELD_EVERY_N_OPS) {
            std::thread::yield_now();
        }
    }

    if unflushed_ops > 0 {
        flush_to_shared(ctx.shared, local_hist, &mut unflushed_ops);
    }
}

fn execute_single_op(
    mode: LoadBenchmarkMode,
    contention: &ContentionTargets,
    tier: &PayloadTier,
    rng: &mut SplitMix64,
) -> bool {
    let r = rng.next_u64();
    match mode {
        LoadBenchmarkMode::ContentionMutex => {
            let start = (r as usize) & (CONTENTION_SLOTS - 1);
            let is_read = ((r >> 8) % 100) < u64::from(CONTENTION_READ_PERCENT);
            let mut guard = lock_unpoisoned(&contention.mutex);
            let mut acc: u64 = 0;
            for offset in 0..CONTENTION_OPS_PER_UNIT {
                let idx = (start + offset) & (CONTENTION_SLOTS - 1);
                if is_read {
                    if let Some(&val) = guard.get(idx) {
                        acc ^= val;
                    }
                } else if let Some(slot) = guard.get_mut(idx) {
                    *slot = slot.wrapping_add(1);
                    acc ^= *slot;
                }
            }
            black_box(acc);
            true
        }
        LoadBenchmarkMode::ContentionRwLock => {
            let start = (r as usize) & (CONTENTION_SLOTS - 1);
            let is_read = ((r >> 8) % 100) < u64::from(CONTENTION_READ_PERCENT);
            let mut acc: u64 = 0;
            if is_read {
                let guard = contention
                    .rwlock
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                for offset in 0..CONTENTION_OPS_PER_UNIT {
                    let idx = (start + offset) & (CONTENTION_SLOTS - 1);
                    if let Some(&val) = guard.get(idx) {
                        acc ^= val;
                    }
                }
            } else {
                let mut guard = contention
                    .rwlock
                    .write()
                    .unwrap_or_else(PoisonError::into_inner);
                for offset in 0..CONTENTION_OPS_PER_UNIT {
                    let idx = (start + offset) & (CONTENTION_SLOTS - 1);
                    if let Some(slot) = guard.get_mut(idx) {
                        *slot = slot.wrapping_add(1);
                        acc ^= *slot;
                    }
                }
            }
            black_box(acc);
            true
        }
        LoadBenchmarkMode::ContentionLockFree => {
            let start = (r as usize) & (CONTENTION_SLOTS - 1);
            let is_read = ((r >> 8) % 100) < u64::from(CONTENTION_READ_PERCENT);
            let mut acc: u64 = 0;
            for offset in 0..CONTENTION_OPS_PER_UNIT {
                let idx = (start + offset) & (CONTENTION_SLOTS - 1);
                if let Some(slot) = contention.lock_free.get(idx) {
                    if is_read {
                        acc ^= slot.0.load(Ordering::Relaxed);
                    } else {
                        acc ^= slot.0.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            black_box(acc);
            true
        }
        LoadBenchmarkMode::SerializationJson => {
            let slot = (r as usize) & (PAYLOADS_PER_TIER - 1);
            let Some(bytes) = tier.json.get(slot) else {
                return false;
            };
            let Ok(parsed) = serde_json::from_slice::<BenchPayload>(bytes) else {
                return false;
            };
            let checksum = parsed.id
                ^ (parsed.data.len() as u64)
                ^ (parsed.tags.len() as u64)
                ^ u64::from(parsed.data.first().copied().unwrap_or(0));
            black_box(checksum);
            true
        }
        LoadBenchmarkMode::SerializationRkyv => {
            let slot = (r as usize) & (PAYLOADS_PER_TIER - 1);
            let Some(bytes) = tier.rkyv.get(slot) else {
                return false;
            };
            let Ok(archived) = access_bench_payload(bytes.as_slice()) else {
                return false;
            };
            let checksum = archived.id.to_native()
                ^ (archived.data.len() as u64)
                ^ (archived.tags.len() as u64)
                ^ u64::from(archived.data.first().copied().unwrap_or(0));
            black_box(checksum);
            true
        }
    }
}

fn flush_to_shared(
    shared: &Mutex<SharedAccumulator>,
    local_hist: &mut Histogram<u64>,
    unflushed_ops: &mut u64,
) {
    let mut acc = lock_unpoisoned(shared);
    // Both histograms share identical fixed bounds (`1..=HIST_MAX_LATENCY_US`, `sigfig = 2`),
    // so `add` merges buckets in-place with zero heap allocation.
    let _ = acc.hist.add(&*local_hist);
    acc.total_ops = acc.total_ops.saturating_add(*unflushed_ops);
    drop(acc);
    local_hist.reset();
    *unflushed_ops = 0;
}

fn clamp_elapsed_ms(elapsed: Duration) -> u32 {
    elapsed.as_millis().min(u128::from(MAX_LOAD_DURATION_MS)) as u32
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait_unpoisoned<'a, T>(
    cvar: &Condvar,
    guard: std::sync::MutexGuard<'a, T>,
) -> std::sync::MutexGuard<'a, T> {
    cvar.wait(guard).unwrap_or_else(PoisonError::into_inner)
}

fn wait_timeout_unpoisoned<'a, T>(
    cvar: &Condvar,
    guard: std::sync::MutexGuard<'a, T>,
    dur: Duration,
) -> (std::sync::MutexGuard<'a, T>, std::sync::WaitTimeoutResult) {
    cvar.wait_timeout(guard, dur)
        .unwrap_or_else(PoisonError::into_inner)
}

fn join_all_or_resume_panic(handles: Vec<std::thread::ScopedJoinHandle<'_, ()>>) {
    let mut first_panic = None;
    for handle in handles {
        if let Err(payload) = handle.join()
            && first_panic.is_none()
        {
            first_panic = Some(payload);
        }
    }
    if let Some(payload) = first_panic {
        std::panic::resume_unwind(payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_finish_guard_prevents_coordinator_deadlock_on_worker_unwind() {
        let phase_lock = Mutex::new(PhaseState {
            phase: RunPhase::Setup,
            ready_workers: 0,
            finished_workers: 0,
            run_start: None,
            deadline: None,
            aborted: false,
        });
        let phase_cvar = Condvar::new();
        let internal_abort = AtomicBool::new(false);

        let started = Instant::now();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            std::thread::scope(|scope| {
                // Worker 0 panics mid-run before marking finished.
                let pl = &phase_lock;
                let pc = &phase_cvar;
                let ia = &internal_abort;
                scope.spawn(move || {
                    let mut guard = WorkerFinishGuard {
                        phase_lock: pl,
                        phase_cvar: pc,
                        internal_abort: ia,
                        marked_ready: false,
                        marked_finished: false,
                        armed: true,
                    };
                    {
                        let mut st = lock_unpoisoned(pl);
                        st.ready_workers += 1;
                        guard.mark_ready();
                        pc.notify_all();
                        while st.phase == RunPhase::Setup && !st.aborted {
                            st = wait_unpoisoned(pc, st);
                        }
                    }
                    panic!("simulated worker OOM/panic");
                });

                // Worker 1 behaves normally and must unblock once Worker 0 unwinds.
                let pl2 = &phase_lock;
                let pc2 = &phase_cvar;
                let ia2 = &internal_abort;
                scope.spawn(move || {
                    let mut guard = WorkerFinishGuard {
                        phase_lock: pl2,
                        phase_cvar: pc2,
                        internal_abort: ia2,
                        marked_ready: false,
                        marked_finished: false,
                        armed: true,
                    };
                    {
                        let mut st = lock_unpoisoned(pl2);
                        st.ready_workers += 1;
                        guard.mark_ready();
                        pc2.notify_all();
                        while st.phase == RunPhase::Setup && !st.aborted {
                            st = wait_unpoisoned(pc2, st);
                        }
                    }
                    while !ia2.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                    let mut st = lock_unpoisoned(pl2);
                    st.finished_workers += 1;
                    guard.mark_finished_and_disarm();
                    pc2.notify_all();
                    while st.phase < RunPhase::Exiting && !st.aborted {
                        st = wait_unpoisoned(pc2, st);
                    }
                });

                // Coordinator transitions to Running, then waits until done or aborted.
                {
                    let mut st = lock_unpoisoned(&phase_lock);
                    while st.ready_workers < 2 && !st.aborted {
                        st = wait_unpoisoned(&phase_cvar, st);
                    }
                    st.phase = RunPhase::Running;
                    phase_cvar.notify_all();
                }

                loop {
                    let mut st = lock_unpoisoned(&phase_lock);
                    if st.finished_workers >= 2 || st.aborted {
                        break;
                    }
                    let (g, _) =
                        wait_timeout_unpoisoned(&phase_cvar, st, Duration::from_millis(50));
                    st = g;
                    if st.finished_workers >= 2 || st.aborted {
                        break;
                    }
                }
            });
        }));

        assert!(res.is_err(), "worker panic should surface cleanly");
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "coordinator or sibling worker deadlocked on worker unwind: {:?}",
            started.elapsed()
        );
        assert!(internal_abort.load(Ordering::Acquire));
    }

    #[test]
    fn poisoned_contention_mutex_and_rwlock_recover_without_panic() {
        let arena = LoadArena::new().expect("arena init");

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = arena.contention.mutex.lock().unwrap();
            panic!("poison mutex");
        }));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = arena.contention.rwlock.write().unwrap();
            panic!("poison rwlock");
        }));

        assert!(arena.contention.mutex.is_poisoned());
        assert!(arena.contention.rwlock.is_poisoned());

        let config = RunnerConfig {
            max_worker_threads: 2,
            hard_timeout_ms: MAX_LOAD_DURATION_MS,
            progress_interval_ms: 100,
            max_ops_per_worker: 200,
        };
        let stop = StopSignal::new();

        for mode in [
            LoadBenchmarkMode::ContentionMutex,
            LoadBenchmarkMode::ContentionRwLock,
        ] {
            let job = ValidatedLoadJob::try_from(protocol_schema::LoadJobRequest {
                mode,
                concurrency: 2,
                duration_ms: 250,
                payload_bytes: 64,
            })
            .unwrap();
            let summary = arena
                .run_job(1, job, &config, &stop, AllocSnapshot::default, |_| {})
                .expect("must recover from poisoned lock");
            assert_eq!(summary.total_ops, 400);
        }
    }
}
