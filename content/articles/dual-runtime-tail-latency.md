---
slug: dual-runtime-tail-latency
title: Why Average Latency Lies: Isolating Tail Latency With Dual Tokio Runtimes
summary: How separating control-plane HTTP/WebSocket traffic from CPU-heavy contention workloads preserves sub-5ms p99 responsiveness on a compact 2-vCPU Linux VPS.
tags: rust, systems, tail-latency, concurrency
lab_preset_url: /lab?mode=serialization_rkyv&concurrency=16&duration_ms=2500&payload_bytes=2048
published: true
published_at: 2026-12-04T02:00:00Z
updated_at: 2026-12-04T02:00:00Z
---

## The Problem With Shared Async Executors

When an interactive benchmark runs inside the same Tokio runtime that serves HTTP pages and WebSocket heartbeats, CPU-bound polling or lock contention starves network tasks. Average latency can still look comfortable while **p99 and p99.9 explode by orders of magnitude**.

On `izenberk.com`, the public editorial platform and the interactive **Systems Lab** share a single static Linux binary on a 2-vCPU / 4 GiB VPS. To keep every visitor's page load crisp even while someone saturates the Load Arena, we split the process into two independent Tokio runtimes:

1. **`rt-control` (Control Plane):** Serves server-rendered HTML from a lock-free `ArcSwap` cache, streams `10 Hz` telemetry frames inside `/lab`, enforces per-IP limits, and coordinates the fair multiplayer queue.
2. **`rt-workload` (Workload Arena):** Receives at most one active benchmark job over a bounded `mpsc(1)` channel and executes contention and serialization kernels inside a pre-allocated fixed memory arena.

## Measuring Every Byte With Zero-Lock Atomics

Instead of guessing heap pressure, the binary installs a custom `TrackingAllocator` wrapping `std::alloc::System`. Every `alloc` and `dealloc` updates cache-line-padded `AtomicU64` counters with `Ordering::Relaxed`:

```rust
unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            self.record_alloc(layout.size());
        }
        ptr
    }
}
```

Linux `VmRSS` is parsed directly from `/proc/self/status` into a fixed stack buffer so the `10 Hz` telemetry ticker performs **zero heap allocations** while observing the process.

## Contention & Zero-Copy Showdown

In the Systems Lab, you can run side-by-side A/B comparisons between:

- **`std::sync::Mutex` vs. `RwLock` vs. Lock-Free Sharded Atomics** under configurable concurrency (`1..=64`)
- **`serde_json` (allocating) vs. `rkyv` (zero-copy `bytecheck`)** on identical `64 B..=4096 B` payloads

Because `rkyv` validates archived bytes in place without constructing owned heap graphs, both `p99.9` latency and allocation rate drop dramatically compared to JSON parsing.

## Try It Live in the Lab

Use the **Launch Preset in Lab** button above to open `/lab` pre-configured for the `rkyv` 2 KiB zero-copy benchmark, pin it to **Slot B**, and compare it directly against the pre-populated baseline in **Slot A**.
