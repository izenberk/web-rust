# Spec 02: Global Telemetry Allocator & Linux OS RSS Reader

## 1. Metadata & Ownership Mode
- **Target Paths:** `Cargo.toml` (add workspace member), `crates/telemetry-alloc/`
- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (Review-driven learning: implement strictly from `LOCKED` spec + Rust concept walkthrough)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (`LOCKED`) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies (`crates/telemetry-alloc`):** **None (`std`-only)**

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - Add `crates/telemetry-alloc` to workspace `members` in root `Cargo.toml`.
  - Generic `TrackingAllocator<A: GlobalAlloc = System>` implementing `GlobalAlloc` (`alloc`, `dealloc`, `alloc_zeroed`, `realloc`) with `#[repr(align(64))]` cache-line-isolated `AtomicU64` counters (`Ordering::Relaxed`).
  - Lock-free `AllocSnapshot` capture and pure, saturating rate/delta calculators (`AllocRates`, `RunAllocDelta`).
  - Allocation-free Linux `/proc/self/status` `VmRSS:` reader (`read_process_rss_bytes`) backed by a pure borrowed parser (`parse_proc_status_vm_rss_bytes`), returning `None` gracefully on non-Linux hosts.
- **Explicit Non-Goals (Deferred to Later JIT Specs):**
  - Installing `#[global_allocator]` inside this library crate (owned by `04-server-control` binary and integration tests).
  - `tikv-jemallocator` integration (pluggable later via `TrackingAllocator<Jemalloc>`).
  - Background polling threads, async tickers, or `protocol-schema` DTO construction (`04-server-control`).

## 3. Public Contracts & Constants

### Compile-Time Upper Bounds
```rust
pub const PROC_STATUS_BUF_BYTES: usize = 8_192; // Fixed stack buffer; zero heap allocation
pub const MAX_PROC_READ_ITERS: usize = 16;      // Bounded read loop cap against short/EINTR reads
pub const BYTES_PER_KIB: u64 = 1_024;
pub const MS_PER_SEC: u64 = 1_000;
pub const CACHE_LINE_ALIGN: usize = 64;
```

### Public Types & Signatures (Sync, Panic-Free, Zero External Deps)
```rust
use std::alloc::{GlobalAlloc, Layout, System};

#[repr(align(64))]
pub struct TrackingAllocator<A = System> { /* private fields */ }

impl TrackingAllocator<System> {
    pub const fn new() -> Self;
}

impl<A> TrackingAllocator<A> {
    pub const fn wrapping(inner: A) -> Self;
    pub fn snapshot(&self) -> AllocSnapshot;
}

// SAFETY: Delegates all raw allocations to `A`; updates atomic counters with
// Ordering::Relaxed only on non-null returns; never allocates or panics inside hooks.
unsafe impl<A: GlobalAlloc> GlobalAlloc for TrackingAllocator<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8;
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout);
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8;
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AllocSnapshot {
    pub heap_in_use_bytes: u64,
    pub total_alloc_ops: u64,
    pub total_dealloc_ops: u64,
    pub total_alloc_bytes: u64,
    pub total_dealloc_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AllocRates {
    pub alloc_ops_per_sec: u64,
    pub dealloc_ops_per_sec: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunAllocDelta {
    pub alloc_bytes_delta: i64,
    pub alloc_count_delta: u64,
    pub total_allocated_bytes: u64,
}

impl AllocSnapshot {
    pub fn rates_since(self, prev: Self, elapsed_ms: u64) -> AllocRates;
    pub fn run_delta_since(self, start: Self) -> RunAllocDelta;
}

pub fn read_process_rss_bytes() -> Option<u64>;
pub fn parse_proc_status_vm_rss_bytes(raw: &[u8]) -> Option<u64>;
```

## 4. Data Layout / Execution Mechanics
- **Atomic Counter Layout & Accounting Invariants:**
  - Store monotonic `AtomicU64` counters (`total_alloc_bytes`, `total_dealloc_bytes`, `total_alloc_ops`, `total_dealloc_ops`) isolated inside `#[repr(align(64))]` so global allocator counters do not share a cache line with adjacent statics.
  - All counter updates use `fetch_add(..., Ordering::Relaxed)` (add-only, zero underflow risk, 2 atomic RMWs per alloc/dealloc).
  - **`alloc` / `alloc_zeroed`:** Delegate to `self.inner`; if returned pointer is non-null, add `layout.size() as u64` to `total_alloc_bytes` and `1` to `total_alloc_ops`. If null, leave all counters unchanged.
  - **`dealloc`:** Delegate to `self.inner`; add `layout.size() as u64` to `total_dealloc_bytes` and `1` to `total_dealloc_ops`.
  - **`realloc`:** Delegate to `self.inner`; if returned pointer is non-null: increment `total_alloc_ops` by `1`; if `new_size >= layout.size()`, add `(new_size - layout.size()) as u64` to `total_alloc_bytes`; else add `(layout.size() - new_size) as u64` to `total_dealloc_bytes` and increment `total_dealloc_ops` by `1`. If null, leave all counters unchanged.
  - **`snapshot()`:** Load `total_dealloc_bytes` before `total_alloc_bytes` (all `Ordering::Relaxed`), and compute `heap_in_use_bytes = total_alloc_bytes.saturating_sub(total_dealloc_bytes)` so transient cross-thread read skew never wraps or panics.
  - **Strict Non-Reentrancy Rule:** No formatting, logging, `Vec`/`String` allocation, mutex locking, or panicking may ever execute inside any `GlobalAlloc` method.
- **Rate & Per-Run Delta Mechanics:**
  - `rates_since(prev, elapsed_ms)`: If `elapsed_ms == 0`, return zeros. Otherwise compute `delta = self.ops.saturating_sub(prev.ops)` and `(u128::from(delta) * u128::from(MS_PER_SEC) / u128::from(elapsed_ms)).min(u128::from(u64::MAX)) as u64` for both alloc and dealloc rates.
  - `run_delta_since(start)`:
    - `alloc_count_delta = self.total_alloc_ops.saturating_sub(start.total_alloc_ops)`
    - `total_allocated_bytes = self.total_alloc_bytes.saturating_sub(start.total_alloc_bytes)`
    - `alloc_bytes_delta = (i128::from(self.heap_in_use_bytes) - i128::from(start.heap_in_use_bytes)).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64`
- **Linux OS RSS Reader & Parser:**
  - On `#[cfg(target_os = "linux")]`, `read_process_rss_bytes` opens `/proc/self/status` and reads into a stack array `[0u8; PROC_STATUS_BUF_BYTES]` in a loop capped at `MAX_PROC_READ_ITERS` (retrying `ErrorKind::Interrupted`, stopping on EOF or buffer full), then calls `parse_proc_status_vm_rss_bytes(&buf[..n])` with **zero heap allocation**.
  - On `#[cfg(not(target_os = "linux"))]`, `read_process_rss_bytes` returns `None`.
  - `parse_proc_status_vm_rss_bytes(raw)` scans `raw` byte-by-byte by `\n` (never requiring whole-file UTF-8), finds a line starting with `b"VmRSS:"`, trims leading/trailing ASCII horizontal whitespace (`b' '`, `b'\t'`, `b'\r'`), parses ASCII digits via `checked_mul(10)` + `checked_add`, requires at least one digit followed by whitespace and exact unit `b"kB"`, and returns `kib.checked_mul(BYTES_PER_KIB)`.

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Inner allocator OOM (`null_mut()`) on `alloc`/`alloc_zeroed`/`realloc` | Null pointer check | Return `null_mut()` without modifying any counter | `0` extra bytes, `0` counter drift |
| Re-entrant allocation inside `GlobalAlloc` hook | Code invariant (no heap calls in hooks) | Prohibited by design; atomic-only path | `0 B` heap, zero deadlock/stack overflow |
| Cross-thread `snapshot()` observes `dealloc > alloc` skew | `saturating_sub` | Clamp `heap_in_use_bytes` to `0` | `O(1)`, zero panic/wrap |
| `rates_since` with `elapsed_ms == 0` or `prev > self` | Explicit zero check + `saturating_sub` | Return `0` ops/sec without div-by-zero or underflow | `O(1)`, zero panic |
| Extreme `delta * 1000` or `heap` diff `> i64::MAX` | `u128`/`i128` widening + clamp | Clamp to `u64::MAX` / `i64::MIN..=i64::MAX` | `O(1)`, zero overflow |
| Non-Linux OS or missing/unreadable `/proc/self/status` | `cfg(target_os = "linux")` / `File::open` `Err` | Return `None` (`N/A` in HUD) | `0 B` heap allocated |
| `/proc/self/status` `> 8_192 B`, non-UTF-8, malformed `VmRSS:`, or KiB overflow | Fixed stack cap + checked decimal parser | Stop at `8_192 B`; return `None` on invalid/overflowing value | `<= 8_192 B` stack, `0 B` heap |

## 6. Falsifiable Acceptance Oracles
1. **Static `#[global_allocator]` & Drop Accounting:** In a dedicated integration test binary installing `#[global_allocator] static ALLOC: TrackingAllocator = TrackingAllocator::new();`, allocating `Vec::<u8>::with_capacity(65_536)` increases `heap_in_use_bytes` by `>= 65_536` and `total_alloc_ops` by `>= 1`; dropping it returns `heap_in_use_bytes` to within baseline and increments `total_dealloc_ops`.
2. **Mock `GlobalAlloc` Exact Accounting:** Wrapping a deterministic mock allocator verifies exact byte/op counts for `alloc`, `dealloc`, `alloc_zeroed`, `realloc` grow (`64 -> 256` adds `+192` alloc bytes), `realloc` shrink (`256 -> 64` adds `+192` dealloc bytes), and `realloc` same-size (`64 -> 64` keeps `heap_in_use_bytes` unchanged).
3. **OOM Null-Return Safety:** Wrapping a mock allocator returning `null_mut()` for `alloc`, `alloc_zeroed`, and `realloc` leaves every field in `AllocSnapshot` unchanged.
4. **Rate Calculation Edge Matrix:** `rates_since` returns `0` for `elapsed_ms = 0`, `1_500` for `delta = 150` over `100 ms`, `0` when `prev > self`, and `u64::MAX` for `delta = u64::MAX` over `1 ms` with zero panics.
5. **Signed Run Delta Matrix:** `run_delta_since` returns `+4_096` on net growth, `-4_096` on net shrink, `0` on equal snapshots, `i64::MAX` for `(u64::MAX, 0)`, and `i64::MIN` for `(0, u64::MAX)`.
6. **`parse_proc_status_vm_rss_bytes` Table:** Returns `Some(12_641_280)` for `"Name:\ttest\nVmRSS:\t   12345 kB\n"`, `Some(0)` for `"VmRSS: 0 kB"`, and `None` for empty slice, missing `VmRSS:`, non-numeric value, wrong unit (`mB`), overflow (`18014398509481984 kB`), or malformed trailing tokens; succeeds when non-UTF-8 bytes appear on unrelated lines.
7. **Zero-Allocation Linux RSS Oracle (`#[cfg(target_os = "linux")]`):** In the global-allocator integration test binary, `read_process_rss_bytes()` returns `Some(rss)` with `rss > 0`, and `total_alloc_ops` delta across the call is strictly `0`.
8. **Multi-Threaded Concurrency Oracle:** 4 threads each executing `10_000` allocate+drop cycles while a 5th thread continuously calls `snapshot()` complete with zero panics, `total_alloc_ops` increased by `>= 40_000`, and stable `heap_in_use_bytes` after threads join.
