# Requirements Brief 06 — Custom Binary WAL & Storage Inspector (Module 03)

> **Status:** FROZEN
> **Target Module:** Systems Lab Module 03 (`Binary WAL`)
> **Architecture References:** `docs/BLUEPRINT.md`, `docs/REDESIGN.md`, `AGENTS.md`

---

## 1. Problem & Success Criteria

Public visitors on `/lab` need an interactive, disk-backed storage engine laboratory that demonstrates checksummed append-only framing, real operating-system durability sync cost, `O(1)` negative lookups via a Bloom filter, byte-level binary inspection, and deterministic crash recovery without endangering shared server stability or editorial latency.

Observable success criteria:
1. Visitors can unlock and use the `03 Binary WAL` tab on `/lab` to execute four live storage primitives: **Append (Upsert)**, **Lookup** (Bloom filter probe followed by exact-offset disk read on hit), **Inspect Frame Hex** (byte-offset breakdown of header and payload regions), and **Simulate Corruption & WAL Replay** (single-bit flip or truncated torn tail).
2. Every append performs a real sequential disk write and real operating-system durability sync, reporting separate write and sync durations, exact segment and byte offset, and checksum; lookups report whether the Bloom filter rejected the key with zero disk reads or verified a real disk read at the indexed byte offset.
3. Fault simulations run non-destructively against an isolated snapshot of the active segment using the exact same verification and replay engine as real startup recovery, highlighting the exact corrupted byte offset, checksum mismatch or truncation point, recovered frame count, and truncated byte count.
4. Initial load on tab `03` (including zero-script crawlers and pre-connection renders) displays real pre-populated seed frames and a rendered Hex Inspector view with zero placeholder dashes, and `/lab` deep links to tab `03` open the module directly.
5. WAL disk activity executes independently of the 5-second CPU benchmark queue, never blocks editorial pages or the 100 ms Runtime HUD, enforces strict storage and rate ceilings, and preserves the `< 80 MiB` idle resident-memory target.

---

## 2. Explicit Non-Goals

- **No deletes or tombstones in v1:** Keys support append/upsert only; deletion markers and garbage collection are excluded.
- **No background log compaction or segment merging:** Storage space is reclaimed strictly via oldest-segment rotation and full index/Bloom rebuild from surviving segments.
- **No range scans, secondary indexes, or multi-record transactions:** Point key lookup and recent-frame inspection carry the demonstration.
- **No destructive mutation of live WAL files from public fault buttons:** Visitors can never corrupt or erase live data seen by other spectators.
- **No Phase 3 Raft Consensus (`04`) work and no telemetry leakage onto editorial routes.**

---

## 3. Actors & Trust Model

- **Public Web Visitors (Untrusted):** Anonymous internet visitors who can inspect WAL state, submit bounded appends, run lookups, inspect frame bytes, and trigger isolated corruption-replay simulations. All keys, values, sequence numbers, and fault options are treated as hostile inputs and strictly validated before touching the storage worker.
- **Concurrent Spectators:** Up to `200` global WebSocket viewers (`5` per IP) automatically receive updated WAL snapshots whenever a committed append lands, while read-only lookups, frame hex inspections, and fault simulations return strictly to the requesting viewer to prevent cross-user UI flicker.
- **Dedicated Serialized Storage Worker:** A single-writer I/O worker isolated from the control plane and separate from the 5-second CPU benchmark slot serializes all disk writes, segment rotations, and file reads so concurrent requests cannot race on file offsets.

---

## 4. Core Invariants & Hard Bounds

1. **Real Disk Durability & Boot Replay:** Every committed append writes sequentially to the active segment file on disk and flushes via operating-system data sync before updating live state; on server startup, existing segments replay sequentially in order, and if the storage directory is empty, `4` deterministic seed frames are persisted so the lab never boots blank.
2. **Truncate-at-First-Corrupt-Tail Recovery:** Both startup boot replay and isolated corruption simulations stop at the first malformed length, invalid payload, checksum mismatch, or truncated tail frame, preserving every valid preceding frame and truncating the damaged tail cleanly.
3. **Non-Destructive Public Fault Isolation:** Fault injection operates strictly on an isolated byte snapshot of the active segment; live segment files, the live in-memory index, and the live Bloom filter are never mutated by fault simulations.
4. **Printable-ASCII & Bounded Input Safety:** Keys and values accept only printable ASCII bytes (no control characters or raw binary injection), validated prior to queuing or disk I/O.
5. **Storage, Memory & Rate Bounds:**
   - Key length: `1..=64` printable ASCII bytes (trimmed, non-empty)
   - Value length: `1..=256` printable ASCII bytes (trimmed, non-empty)
   - Binary frame size: `20..=338` bytes (`18`-byte fixed header + key + value)
   - Maximum size per WAL segment file: `262,144` bytes (`256 KiB`)
   - Maximum retained WAL segment files: `8` segments (`2,097,152` bytes / `2 MiB` hard disk ceiling, strictly below the `10 MiB` blueprint cap)
   - Maximum live in-memory indexed keys: `4,096` keys
   - Fixed Bloom filter size: `8,192` bits (`1,024` bytes) with `5` independent hash probes
   - Recent frame list included in live snapshots: up to `24` latest frames
   - Replay trace steps returned per fault simulation: up to `32` steps
   - Dedicated WAL worker queue depth: `32` pending requests
   - Per-IP WAL write cooldown: `1` append per `1,000 ms`
   - Per-IP WAL read/inspect/simulation cooldown: `1` request per `250 ms`
   - Process idle resident memory ceiling preserved: `< 80 MiB`
   - Client WebSocket frame cap preserved: `16,384` bytes; server frame cap preserved: `65,536` bytes
   - Zero new third-party dependencies in backend or frontend manifests

---

## 5. Failure & Edge-Case Policy

- **Empty, Oversized, or Non-Printable-ASCII Key/Value:** Reject immediately at the ingress boundary with a structured protocol error before enqueuing or allocating storage buffers.
- **WAL Worker Queue Saturated (`32` Pending) or Per-IP Cooldown Active:** Reject immediately with explicit rejection code and retry guidance without blocking other connected viewers or editorial routes.
- **Lookup for Non-Existent Key:** Probe the Bloom filter first; if negative, return an immediate Bloom-rejected result with `0` disk reads. If the Bloom filter produces a false positive, verify absence against the in-memory index and report the false positive honestly with `0` disk reads.
- **Inspect or Fault-Simulate an Evicted/Unknown Frame Sequence:** Return a structured rejection/not-found outcome without panicking or scanning invalid offsets.
- **Corrupt or Torn Segment Tail on Server Startup:** Truncate the affected segment at the first corrupt byte offset, sync the truncation to disk, log a structured warning, and continue booting with all valid preceding records intact.
- **Segment Capacity or Key Cap Reached on Append:** Rotate cleanly to the next monotonic segment file; if retained segments exceed `8`, remove the oldest segment file and rebuild the in-memory index and Bloom filter from surviving segments before acknowledging the append.
- **Disk I/O Failure During Append:** Do not update the in-memory index, Bloom filter, or published spectator snapshot; return a structured error to the requester and log the failure.
- **Invalid URL Deep-Link Parameters:** Fall back safely to default tab state without client errors.

---

## 6. Open Risks / Deferred Decisions

- **Public Content Moderation / Reset Button:** Persistent public entries age out via `2 MiB` ring rotation and are restricted to printable ASCII; adding an owner-authenticated "Reset WAL to Seed" button under `/admin` is `DEFERRED` to a future admin polish pass if ever needed.
- **Configurable `fsync` Toggle (Buffered vs. Sync Comparison):** Comparing buffered page-cache appends against `fsync` durability in an A/B toggle is `DEFERRED` to keep v1 durability semantics unambiguous.

---

## 7. Settled Trade-Off Decisions

| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| **Persistence & Durability** | Real disk WAL under `/opt/mission-control/data/wal/` with OS `fsync`, surviving restarts and seeded when empty | Ephemeral in-memory mock; wipe-on-boot reset | Public visitor entries persist across restarts until rotated out of the `2 MiB` ring, requiring strict printable-ASCII and byte-length guardrails. |
| **Fault Injection Scope** | Non-destructive isolated snapshot copy fed into the real verifier/replay path | Mutating the live shared WAL file directly | Fault simulations inspect a `<= 256 KiB` isolated copy rather than altering live persisted bytes, preserving shared spectator integrity at a tiny bounded copy cost. |
| **Corrupt-Tail Recovery** | Truncate cleanly at the first corrupt or torn tail record | Fail-closed server halt on any corrupt tail; silently skip mid-file corruption | Uncommitted or damaged tail bytes after a crash are discarded automatically, matching standard WAL recovery while preventing boot crash-loops. |
| **Execution Concurrency** | Dedicated serialized WAL I/O worker lane independent of the `5 s` CPU benchmark queue | Sharing the single `1`-active-job CPU benchmark FIFO queue | Adds one dedicated blocking worker thread and a separate per-IP rate limiter in exchange for sub-second interactive WAL latency even while heavy benchmarks run. |
| **Storage Reclamation** | Simple oldest-segment ring rotation (`8 x 256 KiB = 2 MiB`) with index/Bloom rebuild | Background log compaction / LSM merge threads; tombstone deletes | Upserting the same key repeatedly leaves older versions on disk until their segment rotates out, in exchange for deterministic bounded memory and zero background thread complexity. |
