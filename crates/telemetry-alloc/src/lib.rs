//! Global heap telemetry allocator wrapper and zero-allocation Linux RSS reader.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod allocator;
pub mod proc_rss;

/// Fixed stack buffer capacity in bytes for reading `/proc/self/status`.
pub const PROC_STATUS_BUF_BYTES: usize = 8_192;

/// Maximum `read()` loop iterations when reading `/proc/self/status`.
pub const MAX_PROC_READ_ITERS: usize = 16;

/// Number of bytes per kibibyte (`1024`).
pub const BYTES_PER_KIB: u64 = 1_024;

/// Number of milliseconds per second (`1000`).
pub const MS_PER_SEC: u64 = 1_000;

/// Cache-line alignment in bytes used to isolate hot atomic counters.
pub const CACHE_LINE_ALIGN: usize = 64;

pub use allocator::{AllocRates, AllocSnapshot, RunAllocDelta, TrackingAllocator};
pub use proc_rss::{parse_proc_status_vm_rss_bytes, read_process_rss_bytes};
