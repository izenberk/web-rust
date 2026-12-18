# Technical Spec 21 — Custom Binary WAL & Storage Inspector (Module 03)

## 1. Metadata & Ownership Mode

- **Status:** `LOCKED` (approved under user-directed full-automation mode from frozen Brief 06)
- **Target Paths & Ownership Modes:**
  - `crates/protocol-schema` — `shared-contract` (Status is `LOCKED`)
  - `crates/lab-storage` — `agent-delegated` (+ Rust concept walkthrough for human review)
  - `crates/server-control` — `agent-delegated`
  - `web-ui/` — `agent-delegated`
  - `content/tools/mission-control.md` (architecture summary sync only) — `agent-delegated`
- **Linked Requirements Brief:** `docs/briefs/06-binary-wal.md` (`FROZEN`)
- **Dependencies Added:** **None.** Zero additions to root `Cargo.toml` or `web-ui/package.json` (`ADR-0001` preserved). IEEE 802.3 CRC32 and 64-bit double-hashing Bloom filter are implemented in pure safe Rust (`#![forbid(unsafe_code)]`) inside `crates/lab-storage`.

---

## 2. Scope & Explicit Non-Goals

- **In Scope:**
  1. Additive `PROTOCOL_VERSION = 1` wire contracts + `ts-rs` TypeScript bindings in `crates/protocol-schema` for WAL snapshots, appends, Bloom/disk lookups, frame hex inspections, and isolated fault-replay simulations.
  2. New pure-Rust, zero-unsafe, panic-denied crate `crates/lab-storage` implementing append-only binary WAL framing, IEEE 802.3 CRC32, fixed `8,192`-bit `5`-hash Bloom filter, in-memory key-to-offset index, real disk `sync_data()` durability, oldest-segment rotation (`8 x 256 KiB = 2 MiB`), boot-time corrupt-tail truncation + empty-dir deterministic seeding, byte-level frame inspection, and non-destructive isolated fault-replay simulation.
  3. Dedicated serialized WAL I/O worker lane in `crates/server-control` running on `rt-workload` (`WORKLOAD_RT_MAX_BLOCKING_THREADS = 2`), independent of the `5 s` CPU benchmark queue, with bounded channel (`32`), per-IP WAL write (`1,000 ms`) & read (`250 ms`) rate limits, lock-free `ArcSwap<WalStateSnapshot>` initial WS snapshot push, and latest-wins `watch` broadcast on WAL mutations.
  4. Unlocking tab `03 Binary WAL` (`LIVE`) on `/lab` (`web-ui/`): pre-populated baseline snapshot (zero `--` on initial paint), `/lab?tab=wal` deep-link support, Append/Lookup console with Bloom filter telemetry, isolated Bit-Flip & Torn-Write Replay simulator, recent frames table, and color-coded Binary Hex Inspector.
- **Explicit Non-Goals:** Deletes/tombstones, background compaction/merging, range scans, transactions, admin reset UI, or any telemetry/WS elements on editorial routes (`/`, `/articles*`, `/tools*`, `/about`).

---

## 3. Public Contracts & Constants

### 3.1 `crates/protocol-schema` (`constants.rs` & `wire.rs`)

```rust
pub const WAL_MIN_KEY_BYTES: usize = 1;
pub const WAL_MAX_KEY_BYTES: usize = 64;
pub const WAL_MIN_VALUE_BYTES: usize = 1;
pub const WAL_MAX_VALUE_BYTES: usize = 256;
pub const WAL_FRAME_HEADER_BYTES: usize = 18;
pub const WAL_MAX_FRAME_BYTES: usize = WAL_FRAME_HEADER_BYTES + WAL_MAX_KEY_BYTES + WAL_MAX_VALUE_BYTES; // 338
pub const WAL_SEGMENT_MAX_BYTES: u32 = 262_144; // 256 KiB
pub const WAL_MAX_SEGMENTS: u16 = 8;            // 2 MiB total ceiling
pub const WAL_BLOOM_BITS: u32 = 8_192;          // 1 KiB fixed bitset
pub const WAL_BLOOM_HASHES: u8 = 5;
pub const WAL_RECENT_FRAMES_CAP: usize = 24;
pub const WAL_MAX_REPLAY_STEPS: usize = 32;
pub const WAL_MAX_HEX_CHARS: usize = WAL_MAX_FRAME_BYTES * 2; // 676
```

Wire additions (all deriving `Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS`; all `u64` fields validated `<= MAX_SAFE_JS_INT`; ASCII printable `0x20..=0x7E` validation for keys/values, trimmed non-empty):

- `WalFaultKind` (`snake_case`): `BitFlipPayload` | `BitFlipHeader` | `TornWriteTail`.
- `WalLookupStatus` (`snake_case`): `BloomRejected` | `BloomFalsePositive` | `DiskHit`.
- `WalReplayStepStatus` (`snake_case`): `Valid` | `CorruptCrc` | `TornTail` | `InvalidHeader`.
- `WalAppendRequest`: `{ key: String, value: String }` -> `ValidatedWalAppend` (`TryFrom` validates printable ASCII, trimmed non-empty, `1..=64` key, `1..=256` value).
- `WalLookupRequest`: `{ key: String }` -> `ValidatedWalLookup` (`TryFrom` validates printable ASCII, trimmed non-empty, `1..=64` key).
- `WalInspectFrameRequest`: `{ seq: u64 }` -> `ValidatedWalInspectFrame` (`seq >= 1 && seq <= MAX_SAFE_JS_INT`).
- `WalFaultSimRequest`: `{ fault: WalFaultKind, target_seq: Option<u64> }` -> `ValidatedWalFaultSim` (`target_seq`, if `Some`, in `1..=MAX_SAFE_JS_INT`).
- `ClientMessage` / `StrictClientMessage` (`deny_unknown_fields`):
  - `WalAppend(WalAppendRequest)`
  - `WalLookup(WalLookupRequest)`
  - `WalInspectFrame(WalInspectFrameRequest)`
  - `WalSimulateFault(WalFaultSimRequest)`
- `ValidatedClientCommand`: corresponding 4 validated variants.
- `WalFrameSummary`: `{ seq: u64, segment_id: u32, offset: u32, frame_len: u16, crc32: u32, timestamp_ms: u64, key: String, value: String }`.
- `WalStateSnapshot`: `{ active_segment_id: u32, active_segment_bytes: u32, segment_max_bytes: u32, segment_count: u16, max_segments: u16, total_disk_bytes: u32, total_frames: u64, live_keys: u32, rotation_count: u32, bloom_bits: u32, bloom_hashes: u8, bloom_set_bits: u32, bloom_fpr_x10000: u32, last_write_us: u64, last_fsync_us: u64, recent_frames: Vec<WalFrameSummary> }`.
- `WalFrameDetail`: `{ summary: WalFrameSummary, frame_hex: String, key_offset: u16, key_len: u16, value_offset: u16, value_len: u16 }`.
- `WalAppendOutcome`: `{ frame: WalFrameDetail, write_us: u64, fsync_us: u64, rotated: bool, evicted_segments: u16 }`.
- `WalLookupOutcome`: `{ key: String, status: WalLookupStatus, disk_reads: u8, elapsed_us: u64, disk_read_us: u64, bloom_probe_indices: Vec<u16>, crc_verified: bool, frame: Option<WalFrameDetail> }`.
- `WalReplayStep`: `{ frame_index: u16, offset: u32, frame_len: u16, status: WalReplayStepStatus, stored_crc32: Option<u32>, computed_crc32: Option<u32>, key: Option<String> }`.
- `WalFaultSimulation`: `{ fault: WalFaultKind, segment_id: u32, target_seq: u64, mutated_offset: u32, byte_before: u8, byte_after: u8, bit_index: u8, total_frames_before: u32, valid_frames_recovered: u32, corrupt_offset: u32, truncated_bytes: u32, expected_crc32: Option<u32>, observed_crc32: Option<u32>, replay_us: u64, steps: Vec<WalReplayStep>, damaged_frame_hex: String, damaged_rel_offset: Option<u16> }`.
- `ServerMessage`:
  - `WalSnapshot(WalStateSnapshot)`
  - `WalAppendResult(WalAppendOutcome)`
  - `WalLookupResult(WalLookupOutcome)`
  - `WalFrameInspection(WalFrameDetail)`
  - `WalFaultResult(WalFaultSimulation)`
- `RejectionCode`: add `WalNotFound` (for evicted/unknown frame inspection or simulation target) while preserving all existing variants.

### 3.2 `crates/lab-storage` (New Crate — `#![forbid(unsafe_code)]`, Deny Panics)

Module map:
- `src/lib.rs`: crate root, public re-exports, `#![forbid(unsafe_code)]`, panic/indexing denies.
- `src/crc32.rs`: `const` 256-entry IEEE 802.3 CRC32 table (`0xEDB88320`) + `pub fn crc32_ieee(bytes: &[u8]) -> u32`.
- `src/bloom.rs`: `BloomFilter` (`[u64; 128]` = `8,192` bits, `k = 5`, Kirsch-Mitzenmacher double hashing via two deterministic 64-bit mixers), `insert`, `probe_indices -> [u16; 5]`, `might_contain`, `set_bits`, `estimated_fpr_x10000`, `clear`.
- `src/frame.rs`: `encode_frame`, `decode_frame_at`, `replay_segment_bytes`, hex encoder, and ASCII printable validator.
- `src/error.rs`: typed `StorageError` enum (`InvalidConfig`, `InvalidInput`, `NotFound`, `Io`, `SegmentCorrupt`).
- `src/engine.rs`: `WalConfig`, `WalEngine` (`open`, `append`, `lookup`, `inspect_frame`, `simulate_fault`, `snapshot`, `baseline_snapshot`).

Public API:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalConfig {
    pub data_dir: PathBuf,
    pub segment_max_bytes: u32, // clamped 1_024..=WAL_SEGMENT_MAX_BYTES
    pub max_segments: u16,      // clamped 2..=WAL_MAX_SEGMENTS
    pub max_index_keys: u32,    // clamped 16..=4_096
}

impl WalEngine {
    pub fn open(config: WalConfig) -> Result<Self, StorageError>;
    pub fn snapshot(&self) -> WalStateSnapshot;
    pub fn append(&mut self, req: &ValidatedWalAppend, now_unix_ms: u64) -> Result<WalAppendOutcome, StorageError>;
    pub fn lookup(&self, req: &ValidatedWalLookup) -> Result<WalLookupOutcome, StorageError>;
    pub fn inspect_frame(&self, seq: u64) -> Result<WalFrameDetail, StorageError>;
    pub fn simulate_fault(&self, req: &ValidatedWalFaultSim) -> Result<WalFaultSimulation, StorageError>;
}
```

---

## 4. Data Layout / Execution Mechanics

### 4.1 Binary Frame Format (Little-Endian)

```text
Byte Offset   Width   Field         Notes
0..4          4 B     crc32         u32 LE; IEEE 802.3 CRC32 over bytes [4 .. 18 + key_len + val_len]
4..12         8 B     timestamp_ms  u64 LE; Unix epoch milliseconds (<= MAX_SAFE_JS_INT)
12..14        2 B     key_len       u16 LE; strictly 1..=64
14..18        4 B     val_len       u32 LE; strictly 1..=256
18..18+K      K B     key           Printable ASCII (0x20..=0x7E)
18+K..18+K+V  V B     value         Printable ASCII (0x20..=0x7E)
```

- Segment files: `wal-{segment_id:08}.log` inside `data_dir` (8 lowercase decimal digits, monotonic `u32` starting at `1`). Non-matching files are ignored.
- Boot Replay: Read each segment in ascending `segment_id` order (`file_len <= segment_max_bytes` enforced; oversized tail truncated to valid frame boundary). On the first frame whose header is truncated, length exceeds caps, ASCII check fails, payload is truncated, or `crc32` mismatches, truncate the file via `set_len(valid_end_offset)` + `sync_all()`. If zero valid frames exist after scanning all segments, persist `4` deterministic seed frames (`arch:runtime`, `wal:framing`, `bloom:filter`, `fault:recovery`).
- Append & Rotation:
  1. Encode frame into stack/fixed-cap `Vec` (`<= 338 B`).
  2. If `active_segment_bytes + frame_len > segment_max_bytes` or (`live_keys >= max_index_keys` and key is new): rotate to `active_segment_id + 1`. If `segments.len() > max_segments`, delete oldest segment file(s), then rebuild in-memory index, recent-frames ring, and Bloom filter from surviving segments.
  3. Seek/append to active segment file, measure `write_us`, call `file.sync_data()`, measure `fsync_us`.
  4. Only after `sync_data()` succeeds: update `index`, `seq_locations`, `bloom`, `recent_frames`, and counters.
- Isolated Fault Simulation (`simulate_fault`):
  1. Locate target frame inside the active segment (or latest frame in active segment if `target_seq` is `None`; return `NotFound` if target is not in the active segment or WAL is empty).
  2. Read active segment bytes (`<= segment_max_bytes`) into an isolated local `Vec<u8>`.
  3. Apply fault:
     - `BitFlipPayload`: flip bit `0` (`^= 0x01`) of the first value byte (`frame_offset + 18 + key_len`).
     - `BitFlipHeader`: flip bit `0` (`^= 0x01`) of byte `4` (`timestamp_ms` LSB, inside CRC coverage).
     - `TornWriteTail`: truncate the buffer at `last_frame_offset + (last_frame_len / 2).max(1)` (always targeting the active segment's tail frame to model real mid-write crash truncation).
  4. Run `replay_segment_bytes(&mutated_bytes)` — the exact same verifier used during boot replay — and return the structured trace without touching disk or live state.

### 4.2 Dedicated Concurrency Lane (`crates/server-control`)

- `WORKLOAD_RT_MAX_BLOCKING_THREADS` increases from `1` to `2`: one blocking thread for the 1-active-job Load/Sympathy arena, and one dedicated long-lived blocking worker on `rt-workload` draining `mpsc::Receiver<WalWorkerRequest>` (`WAL_CHANNEL_CAPACITY = 32`).
- `ControlHub` holds `wal_snapshot: Arc<ArcSwap<WalStateSnapshot>>`, `wal_snapshot_tx: watch::Sender<(u64, WalStateSnapshot)>`, `wal_tx: mpsc::Sender<WalWorkerRequest>`, and `wal_rate_limiter: Mutex<WalRateLimiter>` (bounded `<= MAX_RATE_LIMIT_ENTRIES = 4_096`, `1_000 ms` write cooldown / `250 ms` read cooldown per canonical IP).
- On WS connect (`ws.rs`), after initial `QueueStatus`, send `ServerMessage::WalSnapshot(hub.latest_wal_snapshot())` directly from `ArcSwap` (zero disk I/O on `rt-control`).
- On `WalAppend` success, the WAL worker updates `ArcSwap`, bumps `wal_snapshot_tx` (latest-wins broadcast to all connected viewers), and sends `WalAppendResult` directly to the requester's `direct_tx`.
- `ServerConfig` adds `wal_data_dir: PathBuf` (`WAL_DATA_DIR`, default `data/wal` in `from_env()`, unique temp dir in tests).

---

## 5. Failure & Safety Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Key/value empty, `> 64 B` / `> 256 B`, or non-printable ASCII (`< 0x20`, `> 0x7E`) | `TryFrom` in `protocol-schema` before queuing | Reject with `ProtocolError::OutOfBounds` -> `ServerError` | `<= 16 KiB` ingress frame |
| Oversized `key_len` / `val_len` on disk (corrupt/tampered file) | Checked against `WAL_MAX_KEY_BYTES` / `WAL_MAX_VALUE_BYTES` *before* slicing/allocating | Truncate segment at corrupt offset during replay; never allocate from untrusted length | `<= 256 KiB` segment read |
| Torn write / truncated tail frame on disk | Remaining slice `< 18` or `< 18 + key_len + val_len` | Truncate segment at exact valid boundary, `sync_all()`, preserve prior frames | `0` panics, `<= 256 KiB` |
| Single-bit flip in header or payload on disk | `crc32_ieee(&frame[4..]) != stored_crc32` | Truncate segment at corrupt frame offset; return `CorruptCrc` in simulator | `0` mutation of live state in sim |
| Flood of `WalAppend` or `WalLookup` from 1 IP or rotating IPs | `WalRateLimiter` (`1_000 ms` write / `250 ms` read, `4_096` IP cap) + `mpsc(32)` | Immediate `JobRejected { RateLimited / QueueFull }` | `<= 4,096` map entries + `32` queued cmds |
| Disk full / write error during `append` | `std::io::Error` from write / `sync_data` | Leave live index, Bloom, and `ArcSwap` untouched; send `ServerError(InternalError)` | `0` state corruption |
| Unknown / evicted `seq` in `WalInspectFrame` or `WalSimulateFault` | `seq_locations` / active-segment lookup miss | Send `JobRejected { code: WalNotFound }` | `O(1)` lookup |
| Active Load/Sympathy benchmark saturating CPU slot | Separate `wal_tx` lane + `WORKLOAD_RT_MAX_BLOCKING_THREADS = 2` | WAL ops complete promptly without waiting behind 5 s benchmark queue | `+1` bounded blocking thread |

---

## 6. Falsifiable Acceptance Oracles

1. **CRC32 Standard Oracle:** `crc32_ieee(b"123456789") == 0xCBF4_3926` and `crc32_ieee(b"") == 0x0000_0000`.
2. **Bloom Filter Zero-False-Negative & Bounds Oracle:** Inserting `500` keys yields `might_contain(k) == true` for all `500` keys (`0` false negatives), probe indices all in `0..8_192`, and observed false-positive rate across `1,000` disjoint keys `< 5%`.
3. **Frame Round-Trip & Exact Byte Offsets Oracle:** Encoding `(ts, "k", "val")` produces `18 + 1 + 3 = 22` bytes with LE `crc32` at `0..4`, LE `ts` at `4..12`, LE `key_len = 1` at `12..14`, LE `val_len = 3` at `14..18`, key at `18..19`, value at `19..22`; flipping any single bit in `0..22` fails CRC verification.
4. **Empty-Dir Deterministic Seeding & Restart Replay Oracle:** Opening an empty dir seeds exactly `4` valid frames on disk; appending `3` more frames, dropping `WalEngine`, and reopening recovers all `7` frames with identical keys, values, and offsets.
5. **Boot Corrupt-Tail Truncation Oracle:** Appending `4` valid frames, appending `10` garbage/torn bytes (or flipping 1 bit in frame 4) directly on disk, and reopening truncates the file cleanly to the end of frame 3 and recovers frames 1..=3 intact.
6. **Segment Rotation & Index/Bloom Rebuild Oracle:** With `segment_max_bytes = 1_024` and `max_segments = 2`, appending enough frames to trigger `>= 3` rotations keeps `segment_count <= 2`, deletes oldest segment files from disk, and ensures lookups for evicted keys return `BloomRejected` (`disk_reads == 0`) after Bloom rebuild.
7. **Lookup Fast-Path & Disk-Hit Oracle:** Missing key returns `WalLookupStatus::BloomRejected` with `disk_reads == 0`; existing key returns `WalLookupStatus::DiskHit` with `disk_reads == 1`, `crc_verified == true`, and matching frame hex.
8. **Non-Destructive Fault Simulation Oracle:** Running `BitFlipPayload`, `BitFlipHeader`, and `TornWriteTail` each returns the exact `mutated_offset`, non-zero `truncated_bytes`, `CorruptCrc` / `TornTail` step, and leaves live `snapshot()` and subsequent `lookup()` results 100% unchanged.
9. **Protocol Wire & `ts-rs` Parity Oracle:** `decode_client_frame` rejects empty/oversized/non-ASCII WAL keys & values and unknown fields; `encode_server_frame` round-trips all 5 new `ServerMessage` variants; `ts-rs` TypeScript bindings match `web-ui/src/generated/protocol/` byte-for-byte.
10. **Control-Plane Isolation & Concurrency Oracle (`server-control`):** Over live `/ws`, connecting emits initial `WalSnapshot` with seeded frames; `WalAppend` broadcasts updated `WalSnapshot` to a second connected viewer; per-IP WAL rate limit returns `RateLimited`; `WalAppend` / `WalLookup` succeed while a Load/Sympathy job is active; editorial routes (`/`, `/articles`, `/tools`, `/about`) retain zero `/lab` or WAL markup.
11. **Quality Gate Oracle:** `./scripts/quality-gates.sh` exits `0` with zero warnings across TypeScript (`typecheck`, `test`, `build`), Rust (`fmt`, `clippy -D warnings`, `test --workspace`), bundle verification, and ops deploy tests.
