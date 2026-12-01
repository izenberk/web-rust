//! Typed error taxonomy for `lab-loadtest`.

use thiserror::Error;

/// Fail-closed error enum for Load Arena initialization, validation, and execution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LoadTestError {
    /// A [`crate::RunnerConfig`] parameter violated its compile-time bounds.
    #[error("invalid runner config field `{field}`: {actual} outside [{min}..={max}]")]
    InvalidConfig {
        field: &'static str,
        actual: u64,
        min: u64,
        max: u64,
    },

    /// Provided `job_id` exceeded `protocol_schema::MAX_SAFE_JS_INT`.
    #[error("job_id {job_id} exceeds MAX_SAFE_JS_INT")]
    InvalidJobId { job_id: u64 },

    /// Pre-allocated arena footprint exceeded [`crate::MAX_ARENA_BYTES`].
    #[error("arena memory footprint {actual} bytes exceeds cap {max} bytes")]
    ArenaBudgetExceeded { actual: usize, max: usize },

    /// Startup serialization or verification of a pre-built benchmark payload failed.
    #[error("failed to initialize pre-allocated benchmark arena")]
    ArenaInitFailed,

    /// Fixed-bound HDR histogram allocation failed.
    #[error("failed to initialize HDR latency histogram")]
    HistogramInitFailed,

    /// OS refused to spawn a scoped worker thread (e.g. `pids.max` / `EAGAIN`).
    #[error("failed to spawn OS worker thread")]
    ThreadSpawnFailed,

    /// A pre-validated benchmark payload failed runtime decode/bytecheck verification.
    #[error("benchmark operation failed integrity verification")]
    BenchmarkIntegrityFailed,
}
