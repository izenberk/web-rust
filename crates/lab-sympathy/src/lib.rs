//! Synchronous, zero-`unsafe`, bounded-memory Mechanical Sympathy Lab benchmark engine.
//!
//! Implements two paired A/B hardware microbenchmarks over a fixed `32 MiB` pre-allocated arena:
//! 1. **False Sharing (`64 B` Cache Line):** Packed `[AtomicU64; 8]` vs. `#[repr(C, align(64))]` padded counters.
//! 2. **Memory Layout (AoS vs. SoA):** `64 B` `#[repr(C, align(64))]` `Entity` array vs. contiguous `EntityColumns`.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod arena;
pub mod config;
pub mod error;
pub mod runner;

/// Hardware cache line width assumed for alignment and layout reporting (`64 B`).
pub const CACHE_LINE_BYTES: usize = 64;

/// Hard memory budget ceiling for [`SympathyArena`] entity data buffers (`32 MiB` exact).
pub const SYMPATHY_MAX_ARENA_BYTES: usize = 32 * 1024 * 1024;

/// Hard compile-time ceiling on physical OS worker threads per False Sharing run.
pub const SYMPATHY_MAX_WORKER_THREADS: usize = 8;

/// Inner loop chunk size for False Sharing atomic counter updates between stop/deadline checks.
pub const FALSE_SHARING_CHUNK_OPS: u64 = 4_096;

/// Inner loop chunk size for AoS vs. SoA entity scans between stop/deadline checks.
pub const AOS_SOA_CHUNK_ENTITIES: usize = 4_096;

/// Default live progress tick emission interval in milliseconds.
pub const SYMPATHY_PROGRESS_INTERVAL_MS: u64 = 150;

pub use arena::{
    Entity, EntityColumns, PackedCounters, PaddedCounter, PaddedCounters, SympathyArena,
};
pub use config::SympathyRunnerConfig;
pub use error::SympathyError;
