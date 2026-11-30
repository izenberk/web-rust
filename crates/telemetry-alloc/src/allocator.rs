//! Lock-free `GlobalAlloc` wrapper and allocation snapshot/rate math.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::MS_PER_SEC;

/// Cache-line-isolated alloc-side counters to avoid false sharing with dealloc threads.
#[repr(align(64))]
struct AllocSide {
    total_alloc_bytes: AtomicU64,
    total_alloc_ops: AtomicU64,
}

/// Cache-line-isolated dealloc-side counters to avoid false sharing with alloc threads.
#[repr(align(64))]
struct DeallocSide {
    total_dealloc_bytes: AtomicU64,
    total_dealloc_ops: AtomicU64,
}

struct AllocCounters {
    alloc: AllocSide,
    dealloc: DeallocSide,
}

impl AllocCounters {
    const fn new() -> Self {
        Self {
            alloc: AllocSide {
                total_alloc_bytes: AtomicU64::new(0),
                total_alloc_ops: AtomicU64::new(0),
            },
            dealloc: DeallocSide {
                total_dealloc_bytes: AtomicU64::new(0),
                total_dealloc_ops: AtomicU64::new(0),
            },
        }
    }
}

/// Global allocator wrapper that tracks live heap usage and allocation counts
/// using relaxed atomic counters with zero locks and zero re-entrant allocations.
#[repr(align(64))]
pub struct TrackingAllocator<A = System> {
    inner: A,
    counters: AllocCounters,
}

impl TrackingAllocator<System> {
    /// Creates a new `TrackingAllocator` wrapping [`std::alloc::System`].
    #[must_use]
    pub const fn new() -> Self {
        Self::wrapping(System)
    }
}

impl Default for TrackingAllocator<System> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A> TrackingAllocator<A> {
    /// Creates a new `TrackingAllocator` wrapping a custom [`GlobalAlloc`] implementation.
    #[must_use]
    pub const fn wrapping(inner: A) -> Self {
        Self {
            inner,
            counters: AllocCounters::new(),
        }
    }

    /// Captures a lock-free point-in-time snapshot of allocator counters.
    #[must_use]
    pub fn snapshot(&self) -> AllocSnapshot {
        // Load dealloc bytes before alloc bytes so transient cross-thread read skew
        // saturates cleanly at 0 rather than underflowing.
        let total_dealloc_bytes = self
            .counters
            .dealloc
            .total_dealloc_bytes
            .load(Ordering::Relaxed);
        let total_alloc_bytes = self
            .counters
            .alloc
            .total_alloc_bytes
            .load(Ordering::Relaxed);
        let total_dealloc_ops = self
            .counters
            .dealloc
            .total_dealloc_ops
            .load(Ordering::Relaxed);
        let total_alloc_ops = self.counters.alloc.total_alloc_ops.load(Ordering::Relaxed);
        let heap_in_use_bytes = total_alloc_bytes.saturating_sub(total_dealloc_bytes);

        AllocSnapshot {
            heap_in_use_bytes,
            total_alloc_ops,
            total_dealloc_ops,
            total_alloc_bytes,
            total_dealloc_bytes,
        }
    }
}

// SAFETY: Every memory operation is delegated verbatim to `self.inner: A`, preserving
// all alignment, size, non-aliasing, and zeroing guarantees of `A`. Counter updates
// use only lock-free `AtomicU64::fetch_add` (`Ordering::Relaxed`) after non-null
// verification, never allocating, locking, or panicking inside allocator hooks.
unsafe impl<A: GlobalAlloc> GlobalAlloc for TrackingAllocator<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Caller upholds `GlobalAlloc::alloc` preconditions for `layout`.
        let ptr = unsafe { self.inner.alloc(layout) };
        if !ptr.is_null() {
            self.counters
                .alloc
                .total_alloc_bytes
                .fetch_add(layout.size() as u64, Ordering::Relaxed);
            self.counters
                .alloc
                .total_alloc_ops
                .fetch_add(1, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Caller upholds `GlobalAlloc::dealloc` preconditions for `ptr` and `layout`.
        unsafe { self.inner.dealloc(ptr, layout) };
        self.counters
            .dealloc
            .total_dealloc_bytes
            .fetch_add(layout.size() as u64, Ordering::Relaxed);
        self.counters
            .dealloc
            .total_dealloc_ops
            .fetch_add(1, Ordering::Relaxed);
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Caller upholds `GlobalAlloc::alloc_zeroed` preconditions for `layout`.
        let ptr = unsafe { self.inner.alloc_zeroed(layout) };
        if !ptr.is_null() {
            self.counters
                .alloc
                .total_alloc_bytes
                .fetch_add(layout.size() as u64, Ordering::Relaxed);
            self.counters
                .alloc
                .total_alloc_ops
                .fetch_add(1, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: Caller upholds `GlobalAlloc::realloc` preconditions for `ptr`, `layout`, and `new_size`.
        let new_ptr = unsafe { self.inner.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            self.counters
                .alloc
                .total_alloc_ops
                .fetch_add(1, Ordering::Relaxed);
            let old_size = layout.size();
            if new_size >= old_size {
                let diff = (new_size - old_size) as u64;
                if diff > 0 {
                    self.counters
                        .alloc
                        .total_alloc_bytes
                        .fetch_add(diff, Ordering::Relaxed);
                }
            } else {
                let diff = (old_size - new_size) as u64;
                self.counters
                    .dealloc
                    .total_dealloc_bytes
                    .fetch_add(diff, Ordering::Relaxed);
                self.counters
                    .dealloc
                    .total_dealloc_ops
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
        new_ptr
    }
}

/// Point-in-time snapshot of process heap metrics captured from [`TrackingAllocator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AllocSnapshot {
    pub heap_in_use_bytes: u64,
    pub total_alloc_ops: u64,
    pub total_dealloc_ops: u64,
    pub total_alloc_bytes: u64,
    pub total_dealloc_bytes: u64,
}

/// Allocation and deallocation rates in operations per second over a sampling window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AllocRates {
    pub alloc_ops_per_sec: u64,
    pub dealloc_ops_per_sec: u64,
}

/// Per-run allocation summary computed between a run's start and end snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunAllocDelta {
    pub alloc_bytes_delta: i64,
    pub alloc_count_delta: u64,
    pub total_allocated_bytes: u64,
}

impl AllocSnapshot {
    /// Computes allocation and deallocation rates (ops/sec) since `prev` over `elapsed_ms`.
    ///
    /// Returns zero rates when `elapsed_ms == 0` and saturates cleanly on counter skew or overflow.
    #[must_use]
    pub fn rates_since(self, prev: Self, elapsed_ms: u64) -> AllocRates {
        if elapsed_ms == 0 {
            return AllocRates::default();
        }

        let alloc_delta = self.total_alloc_ops.saturating_sub(prev.total_alloc_ops);
        let dealloc_delta = self
            .total_dealloc_ops
            .saturating_sub(prev.total_dealloc_ops);

        AllocRates {
            alloc_ops_per_sec: ops_per_sec(alloc_delta, elapsed_ms),
            dealloc_ops_per_sec: ops_per_sec(dealloc_delta, elapsed_ms),
        }
    }

    /// Computes signed live-heap change and total allocation activity since `start`.
    #[must_use]
    pub fn run_delta_since(self, start: Self) -> RunAllocDelta {
        let alloc_count_delta = self.total_alloc_ops.saturating_sub(start.total_alloc_ops);
        let total_allocated_bytes = self
            .total_alloc_bytes
            .saturating_sub(start.total_alloc_bytes);
        let signed_diff = i128::from(self.heap_in_use_bytes) - i128::from(start.heap_in_use_bytes);
        let alloc_bytes_delta =
            signed_diff.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;

        RunAllocDelta {
            alloc_bytes_delta,
            alloc_count_delta,
            total_allocated_bytes,
        }
    }
}

fn ops_per_sec(delta_ops: u64, elapsed_ms: u64) -> u64 {
    let scaled = u128::from(delta_ops) * u128::from(MS_PER_SEC) / u128::from(elapsed_ms);
    scaled.min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of};

    #[test]
    fn alloc_and_dealloc_counters_occupy_distinct_cache_lines() {
        assert!(align_of::<AllocSide>() >= crate::CACHE_LINE_ALIGN);
        assert!(align_of::<DeallocSide>() >= crate::CACHE_LINE_ALIGN);
        let gap = offset_of!(AllocCounters, dealloc) - offset_of!(AllocCounters, alloc);
        assert!(
            gap >= crate::CACHE_LINE_ALIGN,
            "alloc and dealloc counters must be separated by at least 64 bytes (gap={gap})"
        );
    }
}
