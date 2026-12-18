//! Typed error taxonomy for [`crate::SympathyArena`] construction and execution.

use thiserror::Error;

/// Errors returned by Mechanical Sympathy Lab arena construction or execution.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SympathyError {
    /// Combined AoS + SoA pre-allocated arena exceeded [`crate::SYMPATHY_MAX_ARENA_BYTES`].
    #[error("arena memory budget exceeded: {actual} > {max} bytes")]
    ArenaBudgetExceeded { actual: usize, max: usize },

    /// Runner configuration fell outside compile-time safety bounds.
    #[error("invalid sympathy runner configuration: {reason}")]
    InvalidConfig { reason: &'static str },

    /// Another benchmark run is already executing against this [`crate::SympathyArena`].
    #[error("sympathy arena is currently busy with an active run")]
    Busy,

    /// Operating system refused to spawn a scoped worker thread (e.g. `EAGAIN` / `pids.max`).
    #[error("failed to spawn sympathy worker thread")]
    ThreadSpawnFailed,
}
