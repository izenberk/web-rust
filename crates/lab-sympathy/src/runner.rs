//! Synchronous paired A/B benchmark execution for False Sharing and AoS vs. SoA
//! with panic-safe, abortable phase gates and zero-allocation timed measurement windows.

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lab_loadtest::StopSignal;
use protocol_schema::{
    MAX_LOAD_DURATION_MS, MAX_SAFE_JS_INT, RunTerminationReason, SYMPATHY_MAX_SPEEDUP_X100,
    SYMPATHY_MIN_THREADS, SympathyExperimentMode, SympathyHalfMetrics, SympathyPhase,
    SympathyProgressTick, SympathyRunSummary, ValidatedSympathyJob,
};
use telemetry_alloc::AllocSnapshot;

use crate::arena::{Entity, PaddedCounter, SympathyArena};
use crate::config::SympathyRunnerConfig;
use crate::error::SympathyError;
use crate::{
    AOS_SOA_CHUNK_ENTITIES, CACHE_LINE_BYTES, FALSE_SHARING_CHUNK_OPS, SYMPATHY_MAX_WORKER_THREADS,
};

struct HalfOutcome {
    metrics: SympathyHalfMetrics,
    alloc_bytes_delta: i64,
    alloc_count_delta: u64,
}

/// RAII exclusive-use guard upholding single-active-run safety on `&SympathyArena`.
struct ArenaRunGuard<'a> {
    in_use: &'a AtomicBool,
}

impl<'a> ArenaRunGuard<'a> {
    fn try_acquire(in_use: &'a AtomicBool) -> Result<Self, SympathyError> {
        in_use
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self { in_use })
            .map_err(|_| SympathyError::Busy)
    }
}

impl Drop for ArenaRunGuard<'_> {
    fn drop(&mut self) {
        self.in_use.store(false, Ordering::Release);
    }
}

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
    deadline: Option<Instant>,
    aborted: bool,
}

/// RAII guard guaranteeing all scoped workers wake and exit cleanly if the coordinator
/// unwinds (e.g. a caller-supplied `on_progress` or `alloc_snapshot` closure panics)
/// or if partial OS thread spawning fails.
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
/// wakes the coordinator and sibling threads instead of wedging the scope.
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
                state.ready_workers = state.ready_workers.saturating_add(1);
            }
            if !self.marked_finished {
                state.finished_workers = state.finished_workers.saturating_add(1);
            }
            state.aborted = true;
            state.phase = RunPhase::Exiting;
            self.phase_cvar.notify_all();
        }
    }
}

impl SympathyArena {
    /// Executes a paired A/B Mechanical Sympathy Lab job synchronously inside the caller's thread.
    ///
    /// Runs `Phase::Baseline` immediately followed by `Phase::Optimized`, honoring both the fair
    /// per-half timeout (`cfg.per_half_timeout_ms <= 2_250 ms`) and the cooperative `stop` signal.
    pub fn run_job<FAlloc, FProgress>(
        &self,
        job_id: u64,
        job: ValidatedSympathyJob,
        cfg: &SympathyRunnerConfig,
        stop: &StopSignal,
        alloc_snapshot: FAlloc,
        mut on_progress: FProgress,
    ) -> Result<SympathyRunSummary, SympathyError>
    where
        FAlloc: Fn() -> AllocSnapshot,
        FProgress: FnMut(SympathyProgressTick),
    {
        cfg.validate()?;
        let _run_guard = ArenaRunGuard::try_acquire(&self.in_use)?;

        let run_start = Instant::now();
        let host_parallelism = detect_host_parallelism();
        let half_budget = Duration::from_millis(u64::from(cfg.per_half_timeout_ms));
        let progress_interval = Duration::from_millis(cfg.progress_interval_ms);

        match job {
            ValidatedSympathyJob::FalseSharing {
                threads,
                iterations_per_thread,
            } => {
                let effective_threads = usize::from(threads)
                    .min(cfg.max_worker_threads)
                    .max(usize::from(SYMPATHY_MIN_THREADS));

                let baseline = self.run_false_sharing_half(
                    job_id,
                    SympathyPhase::Baseline,
                    effective_threads,
                    iterations_per_thread,
                    run_start,
                    half_budget,
                    progress_interval,
                    stop,
                    &alloc_snapshot,
                    &mut on_progress,
                )?;

                let optimized = self.run_false_sharing_half(
                    job_id,
                    SympathyPhase::Optimized,
                    effective_threads,
                    iterations_per_thread,
                    run_start,
                    half_budget,
                    progress_interval,
                    stop,
                    &alloc_snapshot,
                    &mut on_progress,
                )?;

                Ok(build_summary(
                    job_id,
                    SympathyExperimentMode::FalseSharing,
                    effective_threads as u16,
                    host_parallelism,
                    run_start,
                    stop,
                    baseline,
                    optimized,
                ))
            }
            ValidatedSympathyJob::AosVsSoa {
                entity_count,
                passes,
            } => {
                let count = (entity_count as usize).min(self.entity_capacity());

                let baseline = self.run_aos_half(
                    job_id,
                    count,
                    passes,
                    run_start,
                    half_budget,
                    progress_interval,
                    stop,
                    &alloc_snapshot,
                    &mut on_progress,
                );

                let optimized = self.run_soa_half(
                    job_id,
                    count,
                    passes,
                    run_start,
                    half_budget,
                    progress_interval,
                    stop,
                    &alloc_snapshot,
                    &mut on_progress,
                );

                Ok(build_summary(
                    job_id,
                    SympathyExperimentMode::AosVsSoa,
                    1,
                    host_parallelism,
                    run_start,
                    stop,
                    baseline,
                    optimized,
                ))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_false_sharing_half<FAlloc, FProgress>(
        &self,
        job_id: u64,
        phase: SympathyPhase,
        effective_threads: usize,
        iterations_per_thread: u64,
        run_start: Instant,
        half_budget: Duration,
        progress_interval: Duration,
        stop: &StopSignal,
        alloc_snapshot: &FAlloc,
        on_progress: &mut FProgress,
    ) -> Result<HalfOutcome, SympathyError>
    where
        FAlloc: Fn() -> AllocSnapshot,
        FProgress: FnMut(SympathyProgressTick),
    {
        let util_pct = match phase {
            SympathyPhase::Baseline => (100usize / effective_threads.max(1)).clamp(1, 100) as u8,
            SympathyPhase::Optimized => 100,
        };

        if stop.is_cancelled() || stop.is_timed_out() {
            return Ok(aborted_half(stop, util_pct));
        }

        match phase {
            SympathyPhase::Baseline => self.packed.reset(),
            SympathyPhase::Optimized => self.padded.reset(),
        }

        let target_total_ops = iterations_per_thread.saturating_mul(effective_threads as u64);
        let phase_lock = Mutex::new(PhaseState {
            phase: RunPhase::Setup,
            ready_workers: 0,
            finished_workers: 0,
            deadline: None,
            aborted: false,
        });
        let phase_cvar = Condvar::new();
        let internal_abort = AtomicBool::new(false);
        let half_timed_out = AtomicBool::new(false);
        let progress_slots: [PaddedCounter; SYMPATHY_MAX_WORKER_THREADS] = [
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
            PaddedCounter::new(),
        ];

        let mut half_elapsed = Duration::from_micros(1);
        let mut alloc_before = AllocSnapshot::default();
        let mut alloc_after = AllocSnapshot::default();
        let mut spawn_err: Option<SympathyError> = None;

        let [first_packed, ..] = &self.packed.slots;
        let [first_padded, ..] = &self.padded.slots;
        let [first_progress, ..] = &progress_slots;

        std::thread::scope(|scope| {
            let mut abort_guard = AbortOnDrop {
                phase_lock: &phase_lock,
                phase_cvar: &phase_cvar,
                internal_abort: &internal_abort,
                armed: true,
            };

            let mut spawned = 0usize;
            for idx in 0..effective_threads {
                let target_counter: &AtomicU64 = match phase {
                    SympathyPhase::Baseline => self.packed.slots.get(idx).unwrap_or(first_packed),
                    SympathyPhase::Optimized => self
                        .padded
                        .slots
                        .get(idx)
                        .map_or(&first_padded.value, |p| &p.value),
                };
                let progress_counter = progress_slots
                    .get(idx)
                    .map_or(&first_progress.value, |p| &p.value);
                let lock_ref = &phase_lock;
                let cvar_ref = &phase_cvar;
                let abort_ref = &internal_abort;
                let half_to = &half_timed_out;

                let builder = std::thread::Builder::new().name(format!("sympathy-w{idx}"));
                if builder
                    .spawn_scoped(scope, move || {
                        let mut finish_guard = WorkerFinishGuard {
                            phase_lock: lock_ref,
                            phase_cvar: cvar_ref,
                            internal_abort: abort_ref,
                            marked_ready: false,
                            marked_finished: false,
                            armed: true,
                        };

                        // 1. Announce ready and wait for coordinator to enter Running (delivers deadline lock-free).
                        let deadline = {
                            let mut st = lock_unpoisoned(lock_ref);
                            st.ready_workers = st.ready_workers.saturating_add(1);
                            finish_guard.mark_ready();
                            cvar_ref.notify_all();

                            while st.phase == RunPhase::Setup && !st.aborted {
                                st = cvar_ref.wait(st).unwrap_or_else(PoisonError::into_inner);
                            }
                            if st.aborted || st.phase != RunPhase::Running {
                                finish_guard.mark_finished_and_disarm();
                                return;
                            }
                            st.deadline
                        };

                        // 2. Zero-alloc, mutex-free hot loop.
                        let mut completed = 0u64;
                        while completed < iterations_per_thread {
                            let chunk =
                                (iterations_per_thread - completed).min(FALSE_SHARING_CHUNK_OPS);
                            for _ in 0..chunk {
                                let prev = target_counter.fetch_add(1, Ordering::Relaxed);
                                black_box(prev);
                            }
                            completed = completed.saturating_add(chunk);
                            progress_counter.store(completed, Ordering::Relaxed);

                            if stop.is_stopped() || abort_ref.load(Ordering::Relaxed) {
                                break;
                            }
                            if let Some(dl) = deadline
                                && Instant::now() >= dl
                            {
                                half_to.store(true, Ordering::Release);
                                break;
                            }
                        }

                        // 3. Signal finished and park until coordinator snapshots alloc_after & elapsed.
                        {
                            let mut st = lock_unpoisoned(lock_ref);
                            st.finished_workers = st.finished_workers.saturating_add(1);
                            finish_guard.mark_finished_and_disarm();
                            cvar_ref.notify_all();

                            while st.phase != RunPhase::Exiting && !st.aborted {
                                st = cvar_ref.wait(st).unwrap_or_else(PoisonError::into_inner);
                            }
                        }
                    })
                    .is_err()
                {
                    spawn_err = Some(SympathyError::ThreadSpawnFailed);
                    break;
                }
                spawned = spawned.saturating_add(1);
            }

            if spawn_err.is_some() || spawned < effective_threads {
                // AbortOnDrop wakes all already-spawned threads on drop so scope joins immediately.
                drop(abort_guard);
                return;
            }

            // Wait until every worker thread is spawned and parked before capturing alloc_before.
            {
                let mut st = lock_unpoisoned(&phase_lock);
                while st.ready_workers < effective_threads && !st.aborted {
                    st = phase_cvar.wait(st).unwrap_or_else(PoisonError::into_inner);
                }
                if st.aborted {
                    return;
                }
            }

            // Capture baseline allocator state & start clock strictly outside thread spawn/join.
            alloc_before = alloc_snapshot();
            let half_start = Instant::now();
            let deadline = half_start + half_budget;

            {
                let mut st = lock_unpoisoned(&phase_lock);
                st.deadline = Some(deadline);
                st.phase = RunPhase::Running;
                phase_cvar.notify_all();
            }

            // Wait for workers to finish, dropping phase_lock before invoking on_progress.
            loop {
                let done = {
                    let guard = lock_unpoisoned(&phase_lock);
                    if guard.finished_workers >= effective_threads || guard.aborted {
                        true
                    } else {
                        let (next_guard, _) = phase_cvar
                            .wait_timeout(guard, progress_interval)
                            .unwrap_or_else(PoisonError::into_inner);
                        next_guard.finished_workers >= effective_threads || next_guard.aborted
                    }
                };

                if done {
                    break;
                }

                let ops_so_far: u64 = progress_slots
                    .iter()
                    .take(effective_threads)
                    .map(|p| p.value.load(Ordering::Relaxed))
                    .fold(0u64, u64::saturating_add);
                on_progress(SympathyProgressTick {
                    job_id,
                    mode: SympathyExperimentMode::FalseSharing,
                    phase,
                    elapsed_ms: clamp_elapsed_ms(run_start.elapsed()),
                    progress_pct: compute_phase_pct(phase, ops_so_far, target_total_ops),
                    ops_completed: ops_so_far.min(MAX_SAFE_JS_INT),
                });
            }

            // Capture elapsed time & heap snapshot IMMEDIATELY before letting workers tear down.
            half_elapsed = half_start.elapsed();
            alloc_after = alloc_snapshot();

            {
                let mut st = lock_unpoisoned(&phase_lock);
                st.phase = RunPhase::Exiting;
                phase_cvar.notify_all();
            }
            abort_guard.disarm();
        });

        if let Some(err) = spawn_err {
            return Err(err);
        }

        let total_ops: u64 = match phase {
            SympathyPhase::Baseline => self
                .packed
                .slots
                .iter()
                .take(effective_threads)
                .map(|s| s.load(Ordering::Acquire))
                .fold(0u64, u64::saturating_add),
            SympathyPhase::Optimized => self
                .padded
                .slots
                .iter()
                .take(effective_threads)
                .map(|s| s.value.load(Ordering::Acquire))
                .fold(0u64, u64::saturating_add),
        };
        let observed_total = black_box(total_ops);

        let term_reason = if stop.is_cancelled() {
            RunTerminationReason::Cancelled
        } else if stop.is_timed_out() || half_timed_out.load(Ordering::Acquire) {
            RunTerminationReason::TimeoutClamped
        } else {
            RunTerminationReason::Completed
        };

        let bytes_processed = observed_total.saturating_mul(CACHE_LINE_BYTES as u64);
        let checksum = observed_total.min(MAX_SAFE_JS_INT);

        let metrics = compute_half_metrics(
            half_elapsed,
            observed_total,
            bytes_processed,
            util_pct,
            checksum,
            term_reason,
        );

        Ok(HalfOutcome {
            metrics,
            alloc_bytes_delta: compute_alloc_bytes_delta(alloc_before, alloc_after),
            alloc_count_delta: alloc_after
                .total_alloc_ops
                .saturating_sub(alloc_before.total_alloc_ops)
                .min(MAX_SAFE_JS_INT),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_aos_half<FAlloc, FProgress>(
        &self,
        job_id: u64,
        entity_count: usize,
        passes: u16,
        run_start: Instant,
        half_budget: Duration,
        progress_interval: Duration,
        stop: &StopSignal,
        alloc_snapshot: &FAlloc,
        on_progress: &mut FProgress,
    ) -> HalfOutcome
    where
        FAlloc: Fn() -> AllocSnapshot,
        FProgress: FnMut(SympathyProgressTick),
    {
        if stop.is_cancelled() || stop.is_timed_out() {
            return aborted_half(stop, 25);
        }

        let target_total_ops = (entity_count as u64).saturating_mul(u64::from(passes));
        let aos_slice = self.aos.get(..entity_count).unwrap_or(&self.aos);

        let half_start = Instant::now();
        let half_deadline = half_start + half_budget;
        let mut last_progress = half_start;
        let alloc_before = alloc_snapshot();

        let mut acc = LaneAcc::default();
        let mut total_ops = 0u64;
        let mut timed_out = false;

        'outer: for _ in 0..passes {
            for chunk in aos_slice.chunks(AOS_SOA_CHUNK_ENTITIES) {
                accumulate_aos_chunk(chunk, &mut acc);
                total_ops = total_ops.saturating_add(chunk.len() as u64);

                if stop.is_stopped() {
                    break 'outer;
                }
                let now = Instant::now();
                if now >= half_deadline {
                    timed_out = true;
                    break 'outer;
                }
                if now.saturating_duration_since(last_progress) >= progress_interval {
                    last_progress = now;
                    on_progress(SympathyProgressTick {
                        job_id,
                        mode: SympathyExperimentMode::AosVsSoa,
                        phase: SympathyPhase::Baseline,
                        elapsed_ms: clamp_elapsed_ms(run_start.elapsed()),
                        progress_pct: compute_phase_pct(
                            SympathyPhase::Baseline,
                            total_ops,
                            target_total_ops,
                        ),
                        ops_completed: total_ops.min(MAX_SAFE_JS_INT),
                    });
                }
            }
        }

        let final_sum = black_box(acc.finish());
        let half_elapsed = half_start.elapsed();
        let alloc_after = alloc_snapshot();

        let term_reason = if stop.is_cancelled() {
            RunTerminationReason::Cancelled
        } else if stop.is_timed_out() || timed_out {
            RunTerminationReason::TimeoutClamped
        } else {
            RunTerminationReason::Completed
        };

        let bytes_processed = total_ops.saturating_mul(CACHE_LINE_BYTES as u64);
        let checksum = float_checksum(final_sum, total_ops);

        HalfOutcome {
            metrics: compute_half_metrics(
                half_elapsed,
                total_ops,
                bytes_processed,
                25,
                checksum,
                term_reason,
            ),
            alloc_bytes_delta: compute_alloc_bytes_delta(alloc_before, alloc_after),
            alloc_count_delta: alloc_after
                .total_alloc_ops
                .saturating_sub(alloc_before.total_alloc_ops)
                .min(MAX_SAFE_JS_INT),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_soa_half<FAlloc, FProgress>(
        &self,
        job_id: u64,
        entity_count: usize,
        passes: u16,
        run_start: Instant,
        half_budget: Duration,
        progress_interval: Duration,
        stop: &StopSignal,
        alloc_snapshot: &FAlloc,
        on_progress: &mut FProgress,
    ) -> HalfOutcome
    where
        FAlloc: Fn() -> AllocSnapshot,
        FProgress: FnMut(SympathyProgressTick),
    {
        if stop.is_cancelled() || stop.is_timed_out() {
            return aborted_half(stop, 100);
        }

        let target_total_ops = (entity_count as u64).saturating_mul(u64::from(passes));
        let pos_slice = self
            .soa
            .pos_x
            .get(..entity_count)
            .unwrap_or(&self.soa.pos_x);
        let vel_slice = self
            .soa
            .vel_x
            .get(..entity_count)
            .unwrap_or(&self.soa.vel_x);
        let weight_slice = self
            .soa
            .weight
            .get(..entity_count)
            .unwrap_or(&self.soa.weight);
        let flags_slice = self
            .soa
            .flags
            .get(..entity_count)
            .unwrap_or(&self.soa.flags);

        let half_start = Instant::now();
        let half_deadline = half_start + half_budget;
        let mut last_progress = half_start;
        let alloc_before = alloc_snapshot();

        let mut acc = LaneAcc::default();
        let mut total_ops = 0u64;
        let mut timed_out = false;

        'outer: for _ in 0..passes {
            let mut offset = 0usize;
            while offset < entity_count {
                let end = offset
                    .saturating_add(AOS_SOA_CHUNK_ENTITIES)
                    .min(entity_count);
                let (Some(ps), Some(vs), Some(ws), Some(fs)) = (
                    pos_slice.get(offset..end),
                    vel_slice.get(offset..end),
                    weight_slice.get(offset..end),
                    flags_slice.get(offset..end),
                ) else {
                    break 'outer;
                };

                accumulate_soa_chunk(ps, vs, ws, fs, &mut acc);
                total_ops = total_ops.saturating_add(ps.len() as u64);
                offset = end;

                if stop.is_stopped() {
                    break 'outer;
                }
                let now = Instant::now();
                if now >= half_deadline {
                    timed_out = true;
                    break 'outer;
                }
                if now.saturating_duration_since(last_progress) >= progress_interval {
                    last_progress = now;
                    on_progress(SympathyProgressTick {
                        job_id,
                        mode: SympathyExperimentMode::AosVsSoa,
                        phase: SympathyPhase::Optimized,
                        elapsed_ms: clamp_elapsed_ms(run_start.elapsed()),
                        progress_pct: compute_phase_pct(
                            SympathyPhase::Optimized,
                            total_ops,
                            target_total_ops,
                        ),
                        ops_completed: total_ops.min(MAX_SAFE_JS_INT),
                    });
                }
            }
        }

        let final_sum = black_box(acc.finish());
        let half_elapsed = half_start.elapsed();
        let alloc_after = alloc_snapshot();

        let term_reason = if stop.is_cancelled() {
            RunTerminationReason::Cancelled
        } else if stop.is_timed_out() || timed_out {
            RunTerminationReason::TimeoutClamped
        } else {
            RunTerminationReason::Completed
        };

        // Hot scan touches only 16 B per entity (4 contiguous 4-byte columns).
        let bytes_processed = total_ops.saturating_mul(16);
        let checksum = float_checksum(final_sum, total_ops);

        HalfOutcome {
            metrics: compute_half_metrics(
                half_elapsed,
                total_ops,
                bytes_processed,
                100,
                checksum,
                term_reason,
            ),
            alloc_bytes_delta: compute_alloc_bytes_delta(alloc_before, alloc_after),
            alloc_count_delta: alloc_after
                .total_alloc_ops
                .saturating_sub(alloc_before.total_alloc_ops)
                .min(MAX_SAFE_JS_INT),
        }
    }
}

/// 8-lane independent IEEE-754 accumulator enabling LLVM auto-vectorization on SoA while
/// preserving bit-for-bit identical summation order between AoS and SoA.
#[derive(Default)]
struct LaneAcc {
    l0: f32,
    l1: f32,
    l2: f32,
    l3: f32,
    l4: f32,
    l5: f32,
    l6: f32,
    l7: f32,
}

impl LaneAcc {
    #[inline]
    fn finish(&self) -> f32 {
        ((self.l0 + self.l1) + (self.l2 + self.l3)) + ((self.l4 + self.l5) + (self.l6 + self.l7))
    }
}

#[inline]
fn accumulate_aos_chunk(chunk: &[Entity], acc: &mut LaneAcc) {
    let (groups, remainder) = chunk.as_chunks::<8>();
    for [e0, e1, e2, e3, e4, e5, e6, e7] in groups {
        acc.l0 += (e0.pos_x + e0.vel_x * e0.weight) * f32::from((e0.flags & 1) as u8);
        acc.l1 += (e1.pos_x + e1.vel_x * e1.weight) * f32::from((e1.flags & 1) as u8);
        acc.l2 += (e2.pos_x + e2.vel_x * e2.weight) * f32::from((e2.flags & 1) as u8);
        acc.l3 += (e3.pos_x + e3.vel_x * e3.weight) * f32::from((e3.flags & 1) as u8);
        acc.l4 += (e4.pos_x + e4.vel_x * e4.weight) * f32::from((e4.flags & 1) as u8);
        acc.l5 += (e5.pos_x + e5.vel_x * e5.weight) * f32::from((e5.flags & 1) as u8);
        acc.l6 += (e6.pos_x + e6.vel_x * e6.weight) * f32::from((e6.flags & 1) as u8);
        acc.l7 += (e7.pos_x + e7.vel_x * e7.weight) * f32::from((e7.flags & 1) as u8);
    }
    for e in remainder {
        acc.l0 += (e.pos_x + e.vel_x * e.weight) * f32::from((e.flags & 1) as u8);
    }
}

#[inline]
fn accumulate_soa_chunk(
    pos: &[f32],
    vel: &[f32],
    weight: &[f32],
    flags: &[u32],
    acc: &mut LaneAcc,
) {
    let (p_groups, p_rem) = pos.as_chunks::<8>();
    let (v_groups, v_rem) = vel.as_chunks::<8>();
    let (w_groups, w_rem) = weight.as_chunks::<8>();
    let (f_groups, f_rem) = flags.as_chunks::<8>();

    for (
        (
            ([p0, p1, p2, p3, p4, p5, p6, p7], [v0, v1, v2, v3, v4, v5, v6, v7]),
            [w0, w1, w2, w3, w4, w5, w6, w7],
        ),
        [f0, f1, f2, f3, f4, f5, f6, f7],
    ) in p_groups
        .iter()
        .zip(v_groups.iter())
        .zip(w_groups.iter())
        .zip(f_groups.iter())
    {
        acc.l0 += (*p0 + *v0 * *w0) * f32::from((*f0 & 1) as u8);
        acc.l1 += (*p1 + *v1 * *w1) * f32::from((*f1 & 1) as u8);
        acc.l2 += (*p2 + *v2 * *w2) * f32::from((*f2 & 1) as u8);
        acc.l3 += (*p3 + *v3 * *w3) * f32::from((*f3 & 1) as u8);
        acc.l4 += (*p4 + *v4 * *w4) * f32::from((*f4 & 1) as u8);
        acc.l5 += (*p5 + *v5 * *w5) * f32::from((*f5 & 1) as u8);
        acc.l6 += (*p6 + *v6 * *w6) * f32::from((*f6 & 1) as u8);
        acc.l7 += (*p7 + *v7 * *w7) * f32::from((*f7 & 1) as u8);
    }

    for (((&p, &v), &w), &f) in p_rem
        .iter()
        .zip(v_rem.iter())
        .zip(w_rem.iter())
        .zip(f_rem.iter())
    {
        acc.l0 += (p + v * w) * f32::from((f & 1) as u8);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_summary(
    job_id: u64,
    mode: SympathyExperimentMode,
    effective_threads: u16,
    host_available_parallelism: u16,
    run_start: Instant,
    stop: &StopSignal,
    baseline: HalfOutcome,
    optimized: HalfOutcome,
) -> SympathyRunSummary {
    let terminated_reason = if stop.is_cancelled() {
        RunTerminationReason::Cancelled
    } else if stop.is_timed_out()
        || baseline.metrics.terminated_reason == RunTerminationReason::TimeoutClamped
        || optimized.metrics.terminated_reason == RunTerminationReason::TimeoutClamped
    {
        RunTerminationReason::TimeoutClamped
    } else {
        RunTerminationReason::Completed
    };

    let speedup_x100 = if baseline.metrics.total_ops == 0 || optimized.metrics.total_ops == 0 {
        0
    } else {
        let base = u128::from(baseline.metrics.ns_per_op_x100);
        let opt = u128::from(optimized.metrics.ns_per_op_x100.max(1));
        ((base.saturating_mul(100)) / opt).min(u128::from(SYMPATHY_MAX_SPEEDUP_X100)) as u32
    };

    let alloc_bytes_delta = baseline
        .alloc_bytes_delta
        .saturating_add(optimized.alloc_bytes_delta)
        .clamp(-(MAX_SAFE_JS_INT as i64), MAX_SAFE_JS_INT as i64);
    let alloc_count_delta = baseline
        .alloc_count_delta
        .saturating_add(optimized.alloc_count_delta)
        .min(MAX_SAFE_JS_INT);

    SympathyRunSummary {
        job_id: job_id.min(MAX_SAFE_JS_INT),
        mode,
        effective_threads,
        host_available_parallelism,
        elapsed_ms: clamp_elapsed_ms(run_start.elapsed()),
        terminated_reason,
        baseline: baseline.metrics,
        optimized: optimized.metrics,
        speedup_x100,
        alloc_bytes_delta,
        alloc_count_delta,
    }
}

fn compute_half_metrics(
    elapsed: Duration,
    total_ops: u64,
    bytes_processed: u64,
    cache_line_util_pct: u8,
    checksum: u64,
    terminated_reason: RunTerminationReason,
) -> SympathyHalfMetrics {
    let elapsed_ns = elapsed.as_nanos().max(1);
    let elapsed_us = elapsed.as_micros().max(1).min(u128::from(MAX_SAFE_JS_INT)) as u64;
    let safe_ops = total_ops.min(MAX_SAFE_JS_INT);
    let ops_per_sec = if total_ops == 0 {
        0
    } else {
        (u128::from(total_ops).saturating_mul(1_000_000_000) / elapsed_ns)
            .min(u128::from(MAX_SAFE_JS_INT)) as u64
    };
    let ns_per_op_x100 = if total_ops == 0 {
        0
    } else {
        (elapsed_ns.saturating_mul(100) / u128::from(total_ops))
            .clamp(1, u128::from(MAX_SAFE_JS_INT)) as u64
    };

    SympathyHalfMetrics {
        elapsed_us,
        total_ops: safe_ops,
        ops_per_sec,
        ns_per_op_x100,
        bytes_processed: bytes_processed.min(MAX_SAFE_JS_INT),
        cache_line_util_pct: cache_line_util_pct.clamp(1, 100),
        checksum: checksum.min(MAX_SAFE_JS_INT),
        terminated_reason,
    }
}

fn aborted_half(stop: &StopSignal, cache_line_util_pct: u8) -> HalfOutcome {
    let reason = if stop.is_cancelled() {
        RunTerminationReason::Cancelled
    } else {
        RunTerminationReason::TimeoutClamped
    };
    HalfOutcome {
        metrics: SympathyHalfMetrics {
            elapsed_us: 1,
            total_ops: 0,
            ops_per_sec: 0,
            ns_per_op_x100: 0,
            bytes_processed: 0,
            cache_line_util_pct: cache_line_util_pct.clamp(1, 100),
            checksum: 0,
            terminated_reason: reason,
        },
        alloc_bytes_delta: 0,
        alloc_count_delta: 0,
    }
}

fn float_checksum(sum: f32, total_ops: u64) -> u64 {
    let bits = u64::from(sum.to_bits());
    (bits ^ total_ops.wrapping_mul(0x9E37_79B9)) & MAX_SAFE_JS_INT
}

fn compute_phase_pct(phase: SympathyPhase, ops: u64, target: u64) -> u8 {
    let half_pct = if target == 0 {
        50
    } else {
        ((u128::from(ops).saturating_mul(50)) / u128::from(target)).min(50) as u8
    };
    match phase {
        SympathyPhase::Baseline => half_pct,
        SympathyPhase::Optimized => 50u8.saturating_add(half_pct).min(100),
    }
}

fn clamp_elapsed_ms(elapsed: Duration) -> u32 {
    elapsed.as_millis().min(u128::from(MAX_LOAD_DURATION_MS)) as u32
}

fn detect_host_parallelism() -> u16 {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .clamp(1, usize::from(u16::MAX)) as u16
}

fn compute_alloc_bytes_delta(before: AllocSnapshot, after: AllocSnapshot) -> i64 {
    let delta = i128::from(after.heap_in_use_bytes) - i128::from(before.heap_in_use_bytes);
    delta.clamp(-(MAX_SAFE_JS_INT as i128), MAX_SAFE_JS_INT as i128) as i64
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
