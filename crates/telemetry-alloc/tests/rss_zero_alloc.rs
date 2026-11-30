//! Dedicated single-test integration binary verifying that `read_process_rss_bytes`
//! performs strictly zero heap allocations under a live `#[global_allocator]`.

use telemetry_alloc::{TrackingAllocator, read_process_rss_bytes};

#[global_allocator]
static GLOBAL_ALLOC: TrackingAllocator = TrackingAllocator::new();

#[test]
fn oracle_7_linux_rss_reader_returns_positive_with_zero_heap_allocations() {
    let before = GLOBAL_ALLOC.snapshot();
    for _ in 0..10 {
        let rss = read_process_rss_bytes();
        #[cfg(target_os = "linux")]
        {
            let rss_bytes = rss.expect("Linux /proc/self/status must report VmRSS");
            assert!(rss_bytes > 0, "process RSS must be positive on Linux");
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(rss, None);
        }
    }
    let after = GLOBAL_ALLOC.snapshot();

    assert_eq!(
        after.total_alloc_ops, before.total_alloc_ops,
        "read_process_rss_bytes must perform strictly 0 heap allocations"
    );
    assert_eq!(
        after.total_alloc_bytes, before.total_alloc_bytes,
        "read_process_rss_bytes must allocate strictly 0 bytes"
    );
}
