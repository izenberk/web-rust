//! Runner configuration bounds and lock-free cooperative stop signaling.

use std::sync::atomic::{AtomicBool, Ordering};

use protocol_schema::MAX_LOAD_DURATION_MS;

use crate::error::LoadTestError;
use crate::{
    MAX_OPS_PER_WORKER, MAX_WORKER_THREADS, MIN_PROGRESS_INTERVAL_MS, PROGRESS_TICK_INTERVAL_MS,
};

/// Runtime execution limits for [`crate::LoadArena::run_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerConfig {
    /// Physical OS worker thread cap (`1..=MAX_WORKER_THREADS`).
    pub max_worker_threads: usize,
    /// Hard execution duration cap in milliseconds (`1..=MAX_LOAD_DURATION_MS`).
    pub hard_timeout_ms: u32,
    /// Live progress callback interval in milliseconds (`MIN_PROGRESS_INTERVAL_MS..=MAX_LOAD_DURATION_MS`).
    pub progress_interval_ms: u64,
    /// Safety operation ceiling per worker (`1..=MAX_OPS_PER_WORKER`).
    pub max_ops_per_worker: u64,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        Self {
            max_worker_threads: default_worker_threads(),
            hard_timeout_ms: MAX_LOAD_DURATION_MS,
            progress_interval_ms: PROGRESS_TICK_INTERVAL_MS,
            max_ops_per_worker: MAX_OPS_PER_WORKER,
        }
    }
}

impl RunnerConfig {
    /// Validates all runtime bounds prior to allocating histograms or spawning threads.
    pub fn validate(&self) -> Result<(), LoadTestError> {
        if !(1..=MAX_WORKER_THREADS).contains(&self.max_worker_threads) {
            return Err(LoadTestError::InvalidConfig {
                field: "max_worker_threads",
                actual: self.max_worker_threads as u64,
                min: 1,
                max: MAX_WORKER_THREADS as u64,
            });
        }
        if !(1..=MAX_LOAD_DURATION_MS).contains(&self.hard_timeout_ms) {
            return Err(LoadTestError::InvalidConfig {
                field: "hard_timeout_ms",
                actual: u64::from(self.hard_timeout_ms),
                min: 1,
                max: u64::from(MAX_LOAD_DURATION_MS),
            });
        }
        let max_progress = u64::from(MAX_LOAD_DURATION_MS);
        if !(MIN_PROGRESS_INTERVAL_MS..=max_progress).contains(&self.progress_interval_ms) {
            return Err(LoadTestError::InvalidConfig {
                field: "progress_interval_ms",
                actual: self.progress_interval_ms,
                min: MIN_PROGRESS_INTERVAL_MS,
                max: max_progress,
            });
        }
        if !(1..=MAX_OPS_PER_WORKER).contains(&self.max_ops_per_worker) {
            return Err(LoadTestError::InvalidConfig {
                field: "max_ops_per_worker",
                actual: self.max_ops_per_worker,
                min: 1,
                max: MAX_OPS_PER_WORKER,
            });
        }
        Ok(())
    }
}

/// Computes Control-Plane-safe default worker threads: reserves 1 core on multi-core hosts,
/// falls back to 1 on 1-core hosts, and caps at 4 by default.
#[must_use]
fn default_worker_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .saturating_sub(1)
        .clamp(1, 4)
}

/// Lock-free cooperative stop token backed by `AtomicBool` flags.
///
/// Allows callers (such as `server-control`) to stop an active CPU-bound benchmark
/// cooperatively and distinguish forced cancellation from hard-timeout clamping.
#[derive(Debug, Default)]
pub struct StopSignal {
    cancelled: AtomicBool,
    timed_out: AtomicBool,
}

impl StopSignal {
    /// Creates an active (unstopped) stop signal.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            timed_out: AtomicBool::new(false),
        }
    }

    /// Signals cooperative cancellation (maps to `RunTerminationReason::Cancelled`).
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Signals external hard timeout (maps to `RunTerminationReason::TimeoutClamped`).
    pub fn trigger_timeout(&self) {
        self.timed_out.store(true, Ordering::Release);
    }

    /// Returns `true` if either cancellation or timeout has been triggered.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed) || self.timed_out.load(Ordering::Relaxed)
    }

    /// Returns `true` if cooperative cancellation was signaled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Returns `true` if external timeout clamping was signaled.
    #[must_use]
    pub fn is_timed_out(&self) -> bool {
        self.timed_out.load(Ordering::Acquire)
    }
}
