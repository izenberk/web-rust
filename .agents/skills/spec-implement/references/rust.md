# Rust Implementation Guardrails

Apply these rules whenever implementing Rust crates:

- **No `.clone()` reflex:** Never add `.clone()`, `Arc`, or `.to_owned()` just
  to silence borrow-checker errors (`E0382`, `E0507`)—restructure borrows or
  lifetimes first. Document any unavoidable clone on a hot path.
- **Validate before allocating:** Always verify wire/disk length prefixes
  against compile-time caps (`<= MAX_*`) and remaining input bytes *before*
  calling `Vec::with_capacity` or allocating buffers.
- **Zero panic surface in library/runtime code:** Avoid `.unwrap()`,
  `.expect()`, `panic!()`, unchecked arithmetic on untrusted inputs (use
  `checked_*` / `saturating_*`), and direct slice indexing (`buf[i]`).
- **Sync core, async shell:** Keep CPU-bound loops, parsers, and state machines
  synchronous. Never hold a lock across `.await`, and never rely on
  `tokio::time::timeout` alone to stop tight CPU loops (poll cooperative
  `Arc<AtomicBool>` flags).
- **Respect zero-alloc contracts:** In paths marked allocation-free by the
  spec, avoid `format!`, `String`, `Vec` growth, and heap-allocating `tracing`
  fields.
- **Clean disconnect & drop hygiene:** Ensure WebSocket/channel drops clean up
  queue entries, active-peer counters, and background handles deterministically.