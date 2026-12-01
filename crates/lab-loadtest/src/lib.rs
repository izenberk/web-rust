//! Synchronous, bounded-memory internal Load Arena and HDR tail-latency benchmark engine.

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
pub mod histogram;
pub mod runner;

/// Hard memory budget ceiling for the pre-allocated [`LoadArena`] (`64 MiB`).
pub const MAX_ARENA_BYTES: usize = 64 * 1024 * 1024;

/// Number of power-of-two payload size tiers (`64, 128, 256, 512, 1024, 2048, 4096` bytes).
pub const PAYLOAD_TIER_COUNT: usize = 7;

/// Number of distinct pre-built payloads per size tier (for both JSON and `rkyv`).
pub const PAYLOADS_PER_TIER: usize = 64;

/// Number of fixed slots in the Contention benchmark targets.
pub const CONTENTION_SLOTS: usize = 64;

/// Read percentage for Contention modes (`80%` reads, `20%` writes).
pub const CONTENTION_READ_PERCENT: u8 = 80;

/// Number of consecutive slots touched per measured Contention operation.
pub const CONTENTION_OPS_PER_UNIT: usize = 4;

/// Hard compile-time ceiling on physical OS worker threads per run.
pub const MAX_WORKER_THREADS: usize = 8;

/// Cooperative yield cadence (yield OS thread every `N` operations).
pub const YIELD_EVERY_N_OPS: u64 = 256;

/// Default live progress tick emission interval in milliseconds.
pub const PROGRESS_TICK_INTERVAL_MS: u64 = 200;

/// Minimum allowed live progress tick interval in milliseconds.
pub const MIN_PROGRESS_INTERVAL_MS: u64 = 10;

/// Maximum per-worker operation count per run (safety iteration ceiling).
pub const MAX_OPS_PER_WORKER: u64 = 50_000_000;

/// Upper latency bound recorded in HDR histograms in microseconds (`5 seconds`).
pub const HIST_MAX_LATENCY_US: u64 = 5_000_000;

/// HDR histogram significant figures (`2` digits => `<= 1%` relative error).
pub const HIST_SIGFIG: u8 = 2;

pub use arena::LoadArena;
pub use config::{RunnerConfig, StopSignal};
pub use error::LoadTestError;
pub use histogram::extract_percentiles;
