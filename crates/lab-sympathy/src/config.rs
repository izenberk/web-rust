//! Runtime configuration bounds for Mechanical Sympathy Lab executions.

use protocol_schema::{SYMPATHY_HALF_TIMEOUT_MS, SYMPATHY_MIN_THREADS};

use crate::error::SympathyError;
use crate::{SYMPATHY_MAX_WORKER_THREADS, SYMPATHY_PROGRESS_INTERVAL_MS};

/// Minimum allowed per-half execution cap in milliseconds.
pub const MIN_PER_HALF_TIMEOUT_MS: u32 = 100;

/// Minimum allowed live progress emission interval in milliseconds.
pub const MIN_PROGRESS_INTERVAL_MS: u64 = 10;

/// Maximum allowed live progress emission interval in milliseconds.
pub const MAX_PROGRESS_INTERVAL_MS: u64 = 1_000;

/// Runtime execution limits for [`crate::SympathyArena::run_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SympathyRunnerConfig {
    /// Physical OS worker thread cap for False Sharing (`2..=SYMPATHY_MAX_WORKER_THREADS`).
    pub max_worker_threads: usize,
    /// Fair per-half execution timeout in milliseconds (`100..=SYMPATHY_HALF_TIMEOUT_MS`).
    pub per_half_timeout_ms: u32,
    /// Live progress callback emission cadence in milliseconds (`10..=1_000`).
    pub progress_interval_ms: u64,
}

impl Default for SympathyRunnerConfig {
    fn default() -> Self {
        Self {
            max_worker_threads: default_sympathy_worker_threads(),
            per_half_timeout_ms: SYMPATHY_HALF_TIMEOUT_MS,
            progress_interval_ms: SYMPATHY_PROGRESS_INTERVAL_MS,
        }
    }
}

impl SympathyRunnerConfig {
    /// Validates all runtime bounds prior to running any benchmark kernel.
    pub fn validate(&self) -> Result<(), SympathyError> {
        let min_threads = usize::from(SYMPATHY_MIN_THREADS);
        if !(min_threads..=SYMPATHY_MAX_WORKER_THREADS).contains(&self.max_worker_threads) {
            return Err(SympathyError::InvalidConfig {
                reason: "max_worker_threads must be within 2..=8",
            });
        }
        if !(MIN_PER_HALF_TIMEOUT_MS..=SYMPATHY_HALF_TIMEOUT_MS).contains(&self.per_half_timeout_ms)
        {
            return Err(SympathyError::InvalidConfig {
                reason: "per_half_timeout_ms must be within 100..=2250",
            });
        }
        if !(MIN_PROGRESS_INTERVAL_MS..=MAX_PROGRESS_INTERVAL_MS)
            .contains(&self.progress_interval_ms)
        {
            return Err(SympathyError::InvalidConfig {
                reason: "progress_interval_ms must be within 10..=1000",
            });
        }
        Ok(())
    }
}

/// Computes a safe default worker thread cap for False Sharing (`2..=4`).
///
/// Always allows at least `2` workers so False Sharing can still demonstrate multi-thread
/// contention even on compact 2-vCPU hosts.
#[must_use]
fn default_sympathy_worker_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(2)
        .clamp(usize::from(SYMPATHY_MIN_THREADS), 4)
}
