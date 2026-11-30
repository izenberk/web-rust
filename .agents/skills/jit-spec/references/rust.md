# Rust Spec Design Rules

Apply these rules when authoring specs for Rust crates:

- **Ownership-first signatures:** Prefer borrowed views (`&[u8]`, `&str`,
  slices) on read/parse/validation paths. Justify every owned `Vec<u8>`,
  `String`, or `.clone()` required across a public boundary.
- **Typed errors only:** Define explicit error enums (`thiserror`-compatible)
  with actionable variants. Never specify `anyhow::Error` or `Result<_, String>`
  on library crate boundaries.
- **Sync core, async shell:** Keep parsers, storage engines, benchmarks, and
  state machines synchronous (`fn`, not `async fn`). Confine `async` strictly
  to I/O edge crates.
- **Preemption & cancellation:** Never rely on `tokio::time::timeout` to stop
  CPU-bound loops; specify an `Arc<AtomicBool>` cooperative stop flag plus an
  explicit iteration ceiling.
- **Zero panic surface:** Public APIs must never require `unwrap()`,
  `expect()`, or unchecked slice indexing (`buf[i]`); specify `.get(...)` or
  explicit bounds checks.
- **Cross-boundary parity:** Types serialized across FFI/HTTP/WebSocket
  boundaries must note required derives (`serde`, `ts-rs`, or `rkyv` validated
  access).