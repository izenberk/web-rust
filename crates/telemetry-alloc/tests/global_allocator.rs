//! Dedicated integration test binary installing `TrackingAllocator` as `#[global_allocator]`
//! to verify alloc/drop accounting (Oracle 1) and multi-threaded stress (Oracle 8).
//!
//! Kept as a single `#[test]` entrypoint so `libtest` never spawns sibling harness threads
//! that allocate/deallocate in the background during strict global heap assertions.

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use telemetry_alloc::TrackingAllocator;

#[global_allocator]
static GLOBAL_ALLOC: TrackingAllocator = TrackingAllocator::new();

#[test]
fn global_allocator_oracles_1_and_8() {
    oracle_1_alloc_and_drop_accounting();
    oracle_8_multithreaded_concurrency_stress();
}

fn oracle_1_alloc_and_drop_accounting() {
    const ALLOC_SIZE: usize = 262_144;
    let before = GLOBAL_ALLOC.snapshot();
    let buf: Vec<u8> = black_box(Vec::with_capacity(ALLOC_SIZE));
    let during = GLOBAL_ALLOC.snapshot();

    assert!(
        during.total_alloc_bytes >= before.total_alloc_bytes + ALLOC_SIZE as u64,
        "total_alloc_bytes should rise by at least {ALLOC_SIZE} B"
    );
    assert!(
        during.heap_in_use_bytes >= before.heap_in_use_bytes + ALLOC_SIZE as u64,
        "heap_in_use should rise by at least {ALLOC_SIZE} B (before={}, during={})",
        before.heap_in_use_bytes,
        during.heap_in_use_bytes
    );
    assert!(during.total_alloc_ops > before.total_alloc_ops);

    drop(buf);
    let after = GLOBAL_ALLOC.snapshot();
    assert!(after.total_dealloc_ops > during.total_dealloc_ops);
    assert!(
        after.total_dealloc_bytes >= during.total_dealloc_bytes + ALLOC_SIZE as u64,
        "total_dealloc_bytes must record the freed {ALLOC_SIZE} B allocation"
    );
    assert_eq!(
        after.heap_in_use_bytes, before.heap_in_use_bytes,
        "heap_in_use must return to exact baseline after drop"
    );
}

fn oracle_8_multithreaded_concurrency_stress() {
    let baseline = GLOBAL_ALLOC.snapshot();
    let done = Arc::new(AtomicBool::new(false));
    let start_barrier = Arc::new(Barrier::new(5));

    let reader_done = Arc::clone(&done);
    let reader_barrier = Arc::clone(&start_barrier);
    let reader = thread::spawn(move || {
        reader_barrier.wait();
        let mut samples = 0u64;
        while !reader_done.load(Ordering::Relaxed) {
            let snap = GLOBAL_ALLOC.snapshot();
            black_box(snap.heap_in_use_bytes);
            samples += 1;
        }
        samples
    });

    let mut workers = Vec::with_capacity(4);
    for worker_id in 0..4usize {
        let worker_barrier = Arc::clone(&start_barrier);
        workers.push(thread::spawn(move || {
            worker_barrier.wait();
            for iter in 0..10_000usize {
                let len = 64 + ((worker_id + iter) % 256);
                let v = black_box(vec![0xA5u8; len]);
                drop(v);
            }
        }));
    }

    for handle in workers {
        handle.join().expect("worker thread completed");
    }
    done.store(true, Ordering::Relaxed);
    let samples = reader.join().expect("reader thread completed");
    assert!(samples > 0, "concurrent snapshot reader must take samples");

    let after = GLOBAL_ALLOC.snapshot();
    let alloc_delta = after
        .total_alloc_ops
        .saturating_sub(baseline.total_alloc_ops);
    let dealloc_delta = after
        .total_dealloc_ops
        .saturating_sub(baseline.total_dealloc_ops);
    assert!(
        alloc_delta >= 40_000,
        "expected >= 40,000 allocations across 4 workers, saw {alloc_delta}"
    );
    assert!(
        dealloc_delta >= 40_000,
        "expected >= 40,000 deallocations across 4 workers, saw {dealloc_delta}"
    );
    assert!(
        after.heap_in_use_bytes <= baseline.heap_in_use_bytes + 65_536,
        "heap_in_use should settle near baseline after workers join (baseline={}, after={})",
        baseline.heap_in_use_bytes,
        after.heap_in_use_bytes
    );
}
