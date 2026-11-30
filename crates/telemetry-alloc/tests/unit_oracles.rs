//! Deterministic acceptance tests for mock `GlobalAlloc`, rate/delta math, and `/proc` RSS parsing.

use std::alloc::{GlobalAlloc, Layout, System};
use std::mem::align_of;
use std::ptr::null_mut;

use telemetry_alloc::{
    AllocRates, AllocSnapshot, BYTES_PER_KIB, CACHE_LINE_ALIGN, PROC_STATUS_BUF_BYTES,
    RunAllocDelta, TrackingAllocator, parse_proc_status_vm_rss_bytes,
};

/// Mock allocator that delegates to `System` for real pointers while remaining completely
/// isolated from the process-wide global allocator.
struct IsolatedSystemAlloc;

// SAFETY: Directly delegates every `GlobalAlloc` method to `std::alloc::System`.
unsafe impl GlobalAlloc for IsolatedSystemAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Preconditions upheld by caller.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Preconditions upheld by caller.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Preconditions upheld by caller.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: Preconditions upheld by caller.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// Mock allocator that always simulates Out-Of-Memory by returning `null_mut()`.
struct AlwaysOomAlloc;

// SAFETY: Returning `null_mut()` from `alloc`/`alloc_zeroed`/`realloc` signals OOM per `GlobalAlloc`.
unsafe impl GlobalAlloc for AlwaysOomAlloc {
    unsafe fn alloc(&self, _layout: Layout) -> *mut u8 {
        null_mut()
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {}

    unsafe fn alloc_zeroed(&self, _layout: Layout) -> *mut u8 {
        null_mut()
    }

    unsafe fn realloc(&self, _ptr: *mut u8, _layout: Layout, _new_size: usize) -> *mut u8 {
        null_mut()
    }
}

#[test]
fn cache_line_alignment_and_default_enforced() {
    assert!(align_of::<TrackingAllocator>() >= CACHE_LINE_ALIGN);
    let default_alloc = TrackingAllocator::default();
    assert_eq!(default_alloc.snapshot(), AllocSnapshot::default());
}

#[test]
fn oracle_2_mock_global_alloc_exact_accounting() {
    let alloc = TrackingAllocator::wrapping(IsolatedSystemAlloc);
    assert_eq!(alloc.snapshot(), AllocSnapshot::default());

    let layout_64 = Layout::from_size_align(64, 8).expect("valid layout");
    let layout_128 = Layout::from_size_align(128, 8).expect("valid layout");
    let layout_256 = Layout::from_size_align(256, 8).expect("valid layout");

    // 1. alloc(64)
    // SAFETY: Valid non-zero layout; pointer checked non-null and paired with realloc/dealloc.
    let ptr = unsafe { alloc.alloc(layout_64) };
    assert!(!ptr.is_null());
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 64,
            total_alloc_ops: 1,
            total_dealloc_ops: 0,
            total_alloc_bytes: 64,
            total_dealloc_bytes: 0,
        }
    );

    // 2. realloc grow: 64 -> 256 (+192 alloc bytes, +1 alloc op)
    // SAFETY: `ptr` was allocated by `alloc` with `layout_64`.
    let ptr = unsafe { alloc.realloc(ptr, layout_64, 256) };
    assert!(!ptr.is_null());
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 256,
            total_alloc_ops: 2,
            total_dealloc_ops: 0,
            total_alloc_bytes: 256,
            total_dealloc_bytes: 0,
        }
    );

    // 3. realloc same size: 256 -> 256 (+0 bytes, +1 alloc op)
    // SAFETY: `ptr` was grown to `layout_256`.
    let ptr = unsafe { alloc.realloc(ptr, layout_256, 256) };
    assert!(!ptr.is_null());
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 256,
            total_alloc_ops: 3,
            total_dealloc_ops: 0,
            total_alloc_bytes: 256,
            total_dealloc_bytes: 0,
        }
    );

    // 4. realloc shrink: 256 -> 64 (+192 dealloc bytes, +1 alloc op, +1 dealloc op)
    // SAFETY: `ptr` has layout `layout_256`.
    let ptr = unsafe { alloc.realloc(ptr, layout_256, 64) };
    assert!(!ptr.is_null());
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 64,
            total_alloc_ops: 4,
            total_dealloc_ops: 1,
            total_alloc_bytes: 256,
            total_dealloc_bytes: 192,
        }
    );

    // 5. alloc_zeroed(128)
    // SAFETY: Valid non-zero layout; checked non-null and zeroed.
    let zptr = unsafe { alloc.alloc_zeroed(layout_128) };
    assert!(!zptr.is_null());
    // SAFETY: `zptr` points to 128 valid zero-initialized bytes.
    let zero_slice = unsafe { std::slice::from_raw_parts(zptr, 128) };
    assert!(zero_slice.iter().all(|&b| b == 0));
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 192,
            total_alloc_ops: 5,
            total_dealloc_ops: 1,
            total_alloc_bytes: 384,
            total_dealloc_bytes: 192,
        }
    );

    // 6. dealloc both pointers -> heap_in_use returns to 0.
    // SAFETY: Both pointers match their current layouts and are freed once.
    unsafe {
        alloc.dealloc(ptr, layout_64);
        alloc.dealloc(zptr, layout_128);
    }
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 0,
            total_alloc_ops: 5,
            total_dealloc_ops: 3,
            total_alloc_bytes: 384,
            total_dealloc_bytes: 384,
        }
    );
}

#[test]
fn oracle_3_oom_null_return_leaves_counters_unchanged() {
    let alloc = TrackingAllocator::wrapping(AlwaysOomAlloc);
    let layout = Layout::from_size_align(1024, 8).expect("valid layout");

    // SAFETY: `AlwaysOomAlloc` ignores pointers and returns `null_mut()`.
    unsafe {
        assert!(alloc.alloc(layout).is_null());
        assert!(alloc.alloc_zeroed(layout).is_null());
        assert!(alloc.realloc(null_mut(), layout, 2048).is_null());
        assert!(alloc.realloc(null_mut(), layout, 512).is_null());
    }

    assert_eq!(alloc.snapshot(), AllocSnapshot::default());

    // Failure Matrix Row 3: dealloc > alloc skew saturates heap_in_use_bytes to 0 without panic/wrap.
    // SAFETY: `AlwaysOomAlloc::dealloc` is a no-op that ignores pointers.
    unsafe {
        alloc.dealloc(null_mut(), layout);
    }
    assert_eq!(
        alloc.snapshot(),
        AllocSnapshot {
            heap_in_use_bytes: 0,
            total_alloc_ops: 0,
            total_dealloc_ops: 1,
            total_alloc_bytes: 0,
            total_dealloc_bytes: 1024,
        }
    );
}

#[test]
fn oracle_4_rate_calculation_edge_matrix() {
    let prev = AllocSnapshot {
        heap_in_use_bytes: 100,
        total_alloc_ops: 1_000,
        total_dealloc_ops: 500,
        total_alloc_bytes: 10_000,
        total_dealloc_bytes: 9_900,
    };
    let curr = AllocSnapshot {
        heap_in_use_bytes: 200,
        total_alloc_ops: 1_150,
        total_dealloc_ops: 580,
        total_alloc_bytes: 12_000,
        total_dealloc_bytes: 11_800,
    };

    // elapsed_ms == 0 -> zeros (no divide-by-zero).
    assert_eq!(curr.rates_since(prev, 0), AllocRates::default());

    // Normal 100 ms window: 150 alloc ops -> 1,500 ops/s; 80 dealloc ops -> 800 ops/s.
    assert_eq!(
        curr.rates_since(prev, 100),
        AllocRates {
            alloc_ops_per_sec: 1_500,
            dealloc_ops_per_sec: 800,
        }
    );

    // Swapped / regressed counters saturate to 0.
    assert_eq!(prev.rates_since(curr, 100), AllocRates::default());

    // Extreme delta over 1 ms saturates cleanly at u64::MAX.
    let huge = AllocSnapshot {
        total_alloc_ops: u64::MAX,
        total_dealloc_ops: u64::MAX,
        ..AllocSnapshot::default()
    };
    assert_eq!(
        huge.rates_since(AllocSnapshot::default(), 1),
        AllocRates {
            alloc_ops_per_sec: u64::MAX,
            dealloc_ops_per_sec: u64::MAX,
        }
    );
}

#[test]
fn oracle_5_signed_run_delta_matrix() {
    let start = AllocSnapshot {
        heap_in_use_bytes: 10_000,
        total_alloc_ops: 50,
        total_dealloc_ops: 40,
        total_alloc_bytes: 100_000,
        total_dealloc_bytes: 90_000,
    };

    // Net growth (+4096)
    let grown = AllocSnapshot {
        heap_in_use_bytes: 14_096,
        total_alloc_ops: 62,
        total_dealloc_ops: 45,
        total_alloc_bytes: 108_096,
        total_dealloc_bytes: 94_000,
    };
    assert_eq!(
        grown.run_delta_since(start),
        RunAllocDelta {
            alloc_bytes_delta: 4_096,
            alloc_count_delta: 12,
            total_allocated_bytes: 8_096,
        }
    );

    // Net shrink (-4096)
    let shrunk = AllocSnapshot {
        heap_in_use_bytes: 5_904,
        total_alloc_ops: 55,
        total_dealloc_ops: 50,
        total_alloc_bytes: 101_000,
        total_dealloc_bytes: 95_096,
    };
    assert_eq!(
        shrunk.run_delta_since(start),
        RunAllocDelta {
            alloc_bytes_delta: -4_096,
            alloc_count_delta: 5,
            total_allocated_bytes: 1_000,
        }
    );

    // Equal snapshot -> zero delta
    assert_eq!(start.run_delta_since(start), RunAllocDelta::default());

    // Extreme clamping to i64::MAX and i64::MIN without overflow.
    let max_snap = AllocSnapshot {
        heap_in_use_bytes: u64::MAX,
        ..AllocSnapshot::default()
    };
    let zero_snap = AllocSnapshot::default();
    assert_eq!(
        max_snap.run_delta_since(zero_snap).alloc_bytes_delta,
        i64::MAX
    );
    assert_eq!(
        zero_snap.run_delta_since(max_snap).alloc_bytes_delta,
        i64::MIN
    );
}

#[test]
fn oracle_6_parse_proc_status_vm_rss_table_and_fuzz() {
    // Standard Linux /proc/self/status format
    assert_eq!(
        parse_proc_status_vm_rss_bytes(b"Name:\ttest\nVmPeak:\t   20000 kB\nVmRSS:\t   12345 kB\n"),
        Some(12_345 * BYTES_PER_KIB)
    );

    // Zero KiB, CRLF line ending, and exact max valid KiB (u64::MAX / 1024)
    assert_eq!(parse_proc_status_vm_rss_bytes(b"VmRSS: 0 kB\r\n"), Some(0));
    assert_eq!(
        parse_proc_status_vm_rss_bytes(b"VmRSS: 18014398509481983 kB\n"),
        Some(18_014_398_509_481_983 * BYTES_PER_KIB)
    );

    // Non-UTF-8 noise on unrelated lines must still succeed
    let mut noisy = Vec::new();
    noisy.extend_from_slice(b"Name:\t\xFF\xFE\xFD\nVmRSS:\t 42 kB\nThreads:\t\x80\n");
    assert_eq!(
        parse_proc_status_vm_rss_bytes(&noisy),
        Some(42 * BYTES_PER_KIB)
    );

    // VmRSS at the end of an 8,192 B buffer without trailing newline
    let mut at_end = vec![b'\n'; PROC_STATUS_BUF_BYTES - 15];
    at_end.extend_from_slice(b"VmRSS:   512 kB");
    assert_eq!(at_end.len(), PROC_STATUS_BUF_BYTES);
    assert_eq!(
        parse_proc_status_vm_rss_bytes(&at_end),
        Some(512 * BYTES_PER_KIB)
    );

    // Invalid inputs all return None
    let invalid_cases: &[&[u8]] = &[
        b"",
        b"Name:\ttest\nVmSize:\t 12345 kB\n",
        b"VmRSS:\n",
        b"VmRSS:   \n",
        b"VmRSS: abc kB\n",
        b"VmRSS: -123 kB\n",
        b"VmRSS: 123kB\n",
        b"VmRSS: 123 mB\n",
        b"VmRSS: 123 KB\n",
        b"VmRSS: 123 kB extra\n",
        // u64::MAX / 1024 + 1 = 18_014_398_509_481_984 -> overflows KiB * 1024
        b"VmRSS: 18014398509481984 kB\n",
        // Overflow during decimal parsing (> u64::MAX)
        b"VmRSS: 99999999999999999999999999 kB\n",
    ];
    for &case in invalid_cases {
        assert_eq!(
            parse_proc_status_vm_rss_bytes(case),
            None,
            "expected None for {:?}",
            String::from_utf8_lossy(case)
        );
    }

    // Deterministic arbitrary-bytes fuzz sweep never panics
    let mut state: u64 = 0xD1B5_4A32_D192_ED03;
    for len in [0, 1, 7, 32, 256, PROC_STATUS_BUF_BYTES] {
        let mut buf = vec![0u8; len];
        for b in &mut buf {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = (state & 0xFF) as u8;
        }
        let _ = parse_proc_status_vm_rss_bytes(&buf);
    }
}
