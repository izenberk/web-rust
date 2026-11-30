# Spec 01: Workspace Layout & Phase 1 Protocol Schema

## 1. Metadata & Ownership Mode
- **Target Paths:** `Cargo.toml` (workspace root), `crates/protocol-schema/`
- **Status:** `LOCKED`
- **Owner Mode:** `shared-contract` (edit only after Status is `LOCKED`)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (LOCKED) + [BLUEPRINT.md](../BLUEPRINT.md) (Phase 1) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies (`crates/protocol-schema`):**
  - `serde` (`derive`), `serde_json` — JSON wire framing for Control Plane ↔ Browser
  - `thiserror` — typed library error enum
  - `rkyv` (validated `bytecheck` access) — zero-copy internal Load Arena benchmark schema
  - `ts-rs` (`serde-compat`) — Rust → TypeScript contract generation

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - Convert root `Cargo.toml` to a Cargo virtual workspace (`edition = "2024"`, `resolver = "2"`, shared `[workspace.dependencies]` and `[workspace.lints]`, `members = ["crates/protocol-schema"]`), replacing the placeholder `src/main.rs`.
  - Pure, synchronous, panic-free Phase 1 WebSocket envelope/message types, compile-time bounds, fail-closed client frame decoder, bounded server frame encoder, `rkyv` benchmark payload codec/verifier, and `ts-rs` TypeScript bindings export.
- **Explicit Non-Goals (Deferred to Later JIT Specs):**
  - Phase 2 (`lab-sympathy`, `lab-storage` WAL/Hex) and Phase 3 (`lab-consensus` Raft/Chaos) wire messages.
  - Allocator/OS telemetry collection (`02-telemetry-alloc`), load execution (`03-lab-loadtest`), Axum/Tokio server & queue (`04-server-control`), and browser UI (`05-web-ui-mvp`).

## 3. Public Contracts & Constants

### Compile-Time Upper Bounds
```rust
pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_CLIENT_FRAME_BYTES: usize = 16_384;      // 16 KiB hard ingress cap
pub const MAX_SERVER_FRAME_BYTES: usize = 65_536;      // 64 KiB hard egress cap
pub const MAX_QUEUE_DEPTH: u16 = 32;
pub const MIN_LOAD_CONCURRENCY: u16 = 1;
pub const MAX_LOAD_CONCURRENCY: u16 = 64;              // Logical concurrent workers (OS threads capped downstream for 1-2 core headroom)
pub const MIN_LOAD_DURATION_MS: u32 = 250;
pub const MAX_LOAD_DURATION_MS: u32 = 5_000;           // Hard 5s execution cap
pub const MIN_LOAD_PAYLOAD_BYTES: u16 = 64;
pub const MAX_LOAD_PAYLOAD_BYTES: u16 = 4_096;
pub const MAX_TRACE_TARGET_BYTES: usize = 64;
pub const MAX_TRACE_MESSAGE_BYTES: usize = 256;
pub const MAX_ERROR_DETAIL_BYTES: usize = 256;
pub const MAX_BENCH_TAGS: usize = 16;
pub const MAX_BENCH_TAG_BYTES: usize = 32;
pub const MAX_BENCH_DATA_BYTES: usize = 4_096;
pub const MAX_BENCH_ARCHIVE_BYTES: usize = 8_192;
pub const MAX_SAFE_JS_INT: u64 = (1u64 << 53) - 1;     // 9_007_199_254_740_991 (IEEE-754 safe integer)
```

### Wire Types (`derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)`)
All `u64`/`i64` fields exported to TypeScript use `#[ts(type = "number")]` (values stay within IEEE-754 safe integer bounds `<= 2^53 - 1`, avoiding `JSON.parse` vs `bigint` mismatch). All client-ingress structs/enums derive `#[serde(deny_unknown_fields)]`.

- **`ClientEnvelope`**: `{ pub v: u16, pub msg: ClientMessage }`
- **`ClientMessage`** (`#[serde(tag = "type", content = "payload", rename_all = "snake_case")]`):
  - `SubmitLoadJob(LoadJobRequest)`
  - `CancelQueuedJob { job_id: u64 }`
  - `Ping { client_ts_ms: u64 }`
- **`LoadJobRequest`**: `{ pub mode: LoadBenchmarkMode, pub concurrency: u16, pub duration_ms: u32, pub payload_bytes: u16 }`
- **`LoadBenchmarkMode`** (`#[serde(rename_all = "snake_case")]`): `ContentionMutex`, `ContentionRwLock`, `ContentionLockFree`, `SerializationJson`, `SerializationRkyv`
- **`ValidatedLoadJob`** (private fields + getter methods; constructible **only** via `TryFrom<LoadJobRequest>`): guarantees `concurrency`, `duration_ms`, and `payload_bytes` are within compile-time bounds.
- **`ValidatedClientCommand`**: `SubmitLoadJob(ValidatedLoadJob)` | `CancelQueuedJob { job_id: u64 }` | `Ping { client_ts_ms: u64 }`
- **`ServerEnvelope`**: `{ pub v: u16, pub seq: u64, pub ts_ms: u64, pub msg: ServerMessage }`
- **`ServerMessage`** (`#[serde(tag = "type", content = "payload", rename_all = "snake_case")]`):
  - `Pong { client_ts_ms: u64, server_ts_ms: u64 }`
  - `TelemetryTick(TelemetrySnapshot)`
  - `QueueStatus(QueueStatusSnapshot)`
  - `JobAccepted { job_id: u64, queue_position: u16 }`
  - `JobCancelled { job_id: u64 }`
  - `JobRejected { code: RejectionCode, retry_after_ms: Option<u32> }`
  - `LoadProgress(LoadProgressTick)`
  - `LoadCompleted(LoadRunSummary)`
  - `TraceEvent(TraceLogEvent)`
  - `ServerError(ProtocolErrorFrame)`
- **`TelemetrySnapshot`**: `{ heap_in_use_bytes: u64, rss_bytes: Option<u64>, alloc_ops_per_sec: u64, dealloc_ops_per_sec: u64, active_workload_tasks: u32, connected_peers: u32, uptime_ms: u64 }`
- **`QueueStatusSnapshot`**: `{ active_job_id: Option<u64>, active_mode: Option<LoadBenchmarkMode>, queued_count: u16, max_queue_depth: u16, spectator_count: u32, your_job_id: Option<u64>, your_position: Option<u16> }`
- **`LatencyPercentilesUs`**: `{ p50_us: u64, p95_us: u64, p99_us: u64, p999_us: u64, max_us: u64 }` (invariant: monotonic non-decreasing)
- **`LoadProgressTick`**: `{ job_id: u64, mode: LoadBenchmarkMode, elapsed_ms: u32, total_ops: u64, ops_per_sec: u64, latency: LatencyPercentilesUs }`
- **`LoadRunSummary`**: `{ job_id: u64, mode: LoadBenchmarkMode, elapsed_ms: u32, terminated_reason: RunTerminationReason, total_ops: u64, ops_per_sec: u64, latency: LatencyPercentilesUs, alloc_bytes_delta: i64, alloc_count_delta: u64 }`
- **`RunTerminationReason`**: `Completed` | `TimeoutClamped` | `Cancelled` *(reserved for server shutdown/forced stop; mid-run requester disconnect finishes for spectators)*
- **`TraceLevel`**: `Info` | `Warn` | `Error`
- **`TraceLogEvent`**: `{ ts_us: u64, level: TraceLevel, target: String, message: String }`
- **`RejectionCode`**: `QueueFull` | `RateLimited` | `ClientAlreadyQueued` | `JobNotCancellable` | `InvalidRequest` | `ServerBusy`
- **`ErrorCode`**: `FrameTooLarge` | `UnsupportedVersion` | `MalformedJson` | `OutOfBounds` | `SlowConsumer` | `InternalEncodingError`
- **`ProtocolErrorFrame`**: `{ code: ErrorCode, detail: String }`

### Internal Zero-Copy Benchmark Type (`rkyv`)
- **`BenchPayload`** (`derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)` with `#[rkyv(check_bytes)]`):
  `{ pub id: u64, pub ts_ns: u64, pub flags: u32, pub tags: Vec<String>, pub data: Vec<u8> }`

### Error Taxonomy & Public Functions (Sync, Panic-Free)
```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    FrameTooLarge { actual: usize, max: usize },
    UnsupportedVersion { actual: u16, expected: u16 },
    InvalidUtf8,
    MalformedJson,
    FieldOutOfBounds { field: &'static str, actual: u64, min: u64, max: u64 },
    InvalidLatencyOrder,
    InvalidQueueState,
    ArchiveTooLarge { actual: usize, max: usize },
    InvalidArchive,
    SerializationFailed,
}

pub fn decode_client_frame(raw: &[u8]) -> Result<ValidatedClientCommand, ProtocolError>;
pub fn encode_server_frame(env: &ServerEnvelope, out: &mut Vec<u8>) -> Result<(), ProtocolError>;
pub fn validate_server_envelope(env: &ServerEnvelope) -> Result<(), ProtocolError>;
pub fn validate_bench_payload(payload: &BenchPayload) -> Result<(), ProtocolError>;
pub fn archive_bench_payload(payload: &BenchPayload) -> Result<rkyv::util::AlignedVec, ProtocolError>;
pub fn access_bench_payload(bytes: &[u8]) -> Result<&ArchivedBenchPayload, ProtocolError>;
```
*Ownership justification:* `decode_client_frame` and `access_bench_payload` borrow `&[u8]`; `encode_server_frame` writes into a caller-reusable `&mut Vec<u8>` (cleared before write, truncated on cap violation). Owned `String`/`Vec` exist only in wire DTOs (`TraceLogEvent`, `ProtocolErrorFrame`, `BenchPayload`) and are bounded prior to encoding.

## 4. Data Layout / Execution Mechanics
- **Client Ingress Pipeline (strict fail-closed order):**
  1. Reject `raw.len() > MAX_CLIENT_FRAME_BYTES` with `FrameTooLarge` **before** any UTF-8 check or JSON allocation.
  2. Validate UTF-8 via `std::str::from_utf8(raw)` → `InvalidUtf8`.
  3. Peek envelope header `{ "v": u16 }` (validating JSON syntax + default 128-depth guard → `MalformedJson`) and verify `v == PROTOCOL_VERSION` → `UnsupportedVersion` *before* strict message decoding so unknown future v2 commands deterministically return `UnsupportedVersion`.
  4. Deserialize `ClientEnvelope` strictly (`deny_unknown_fields`) → `MalformedJson`.
  5. Validate bounds: `LoadJobRequest` → `ValidatedLoadJob` (`concurrency`, `duration_ms`, `payload_bytes`) and `u64` wire fields (`job_id`, `client_ts_ms`) `<= MAX_SAFE_JS_INT` → `FieldOutOfBounds`.
- **Server Egress Pipeline:**
  1. `validate_server_envelope` checks `env.v == PROTOCOL_VERSION`, all wire `u64`/`i64` fields within `±MAX_SAFE_JS_INT`, latency monotonicity (`p50 <= p95 <= p99 <= p999 <= max`), `QueueStatusSnapshot` bounds & cross-field consistency (`max_queue_depth <= MAX_QUEUE_DEPTH`, `queued_count <= max_queue_depth`, `active_job_id.is_some() == active_mode.is_some()`, `your_job_id.is_some() == your_position.is_some()`, `pos == 0` requires active job, `pos > 0` requires `pos <= queued_count` → `InvalidQueueState`), `target.len() <= MAX_TRACE_TARGET_BYTES`, `message.len() <= MAX_TRACE_MESSAGE_BYTES`, and `detail.len() <= MAX_ERROR_DETAIL_BYTES`.
  2. Serialize into `out` (after `out.clear()`) through a bounded `Write` adapter capped at `MAX_SERVER_FRAME_BYTES` so `out` never grows past `64 KiB`; on overflow, clear `out` and return `FrameTooLarge`.
- **`rkyv` Zero-Copy Path:**
  - `archive_bench_payload` calls `validate_bench_payload` first (checking `tags.len() <= MAX_BENCH_TAGS`, each tag `<= MAX_BENCH_TAG_BYTES`, `data.len() <= MAX_BENCH_DATA_BYTES`), serializes to `AlignedVec`, and verifies `buf.len() <= MAX_BENCH_ARCHIVE_BYTES`.
  - `access_bench_payload` rejects `bytes.len() > MAX_BENCH_ARCHIVE_BYTES` first, then executes `rkyv::access::<ArchivedBenchPayload, rkyv::rancor::Error>(bytes)` (enforcing alignment, pointer bounds, and UTF-8 via `bytecheck`) with zero heap allocation; any error maps to `InvalidArchive`.
- **TypeScript Binding Parity:**
  - `ts-rs` exports all public wire types to `web-ui/src/generated/protocol/` via a dedicated export test; `quality-gates` / `cargo test -p protocol-schema` asserts generated `.ts` output matches committed bindings (or compiles cleanly once `web-ui/` exists in Spec 05).

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Client WS frame `> 16_384 B` | Pre-parse `raw.len()` check | Return `Err(FrameTooLarge)` | `0 B` heap allocated, `O(1)` |
| Invalid UTF-8 bytes | `std::str::from_utf8` | Return `Err(InvalidUtf8)` | `0 B` heap allocated, `O(N)` `<= 16 KiB` |
| Malformed / deeply nested / unknown-field JSON | `serde_json` + `deny_unknown_fields` | Return `Err(MalformedJson)` | Bounded by `16 KiB` input & `serde_json` depth cap |
| Wrong `v` (e.g., `0`, `2`, `65535`) | Explicit version equality check | Return `Err(UnsupportedVersion)` | Bounded by single small envelope |
| Out-of-range `LoadJobRequest` fields | `ValidatedLoadJob::try_from` | Return `Err(FieldOutOfBounds)` with exact field name | `0` downstream jobs created |
| Non-monotonic `LatencyPercentilesUs` | `validate_server_envelope` | Return `Err(InvalidLatencyOrder)` | `0` bytes written to `out` |
| Oversized server frame or trace/error string | `validate_server_envelope` + post-encode cap | Clear `out`, return `Err(FieldOutOfBounds \| FrameTooLarge)` | `<= 64 KiB` in caller buffer |
| Oversized `rkyv` input (`> 8_192 B`) | Pre-check `bytes.len()` | Return `Err(ArchiveTooLarge)` | `0 B` allocated, `O(1)` |
| Corrupted / truncated / misaligned `rkyv` bytes | `rkyv::access` (`bytecheck`) | Return `Err(InvalidArchive)`, never panic or UB | `0 B` heap allocated |

## 6. Falsifiable Acceptance Oracles
1. **Ingress Size Gate:** `decode_client_frame(&vec![b' '; MAX_CLIENT_FRAME_BYTES + 1])` returns `Err(ProtocolError::FrameTooLarge { actual: 16_385, max: 16_384 })`.
2. **UTF-8 & JSON Rejection:** Invalid UTF-8 returns `Err(InvalidUtf8)`; malformed JSON and valid JSON with an extra unknown key (e.g., `"extra": 1`) both return `Err(MalformedJson)`.
3. **Version Gate:** Valid JSON with `"v": 2` returns `Err(UnsupportedVersion { actual: 2, expected: 1 })`.
4. **LoadJob Boundary Matrix:** Exact min (`1, 250, 64`) and exact max (`64, 5_000, 4_096`) succeed; each field at `min - 1` (`0`, `249`, `63`) and `max + 1` (`65`, `5_001`, `4_097`) returns `Err(FieldOutOfBounds)` with the matching `field` name.
5. **Egress Validation & Buffer Reuse:** `encode_server_frame` succeeds for every `ServerMessage` variant, produces valid JSON parseable back to equal `ServerEnvelope`, rejects `p95_us < p50_us` with `Err(InvalidLatencyOrder)`, and clears `out` on failure.
6. **Zero-Copy `rkyv` Round-Trip & Fault Injection:** Valid `BenchPayload` (including max-bounds `16` tags × `32 B` + `4_096 B` data) round-trips through `archive_bench_payload` → `access_bench_payload` matching all fields; corrupting archived UTF-8 tag bytes or root metadata/pointers, truncating at every length `0..len`, unaligned sub-slice `&buf[1..]`, and `len = MAX_BENCH_ARCHIVE_BYTES + 1` all return `Err(InvalidArchive | ArchiveTooLarge)`, and flipping any single byte across the buffer never panics.
7. **Property / Fuzz Invariants:** Arbitrary byte slices (`0..32_768 B`) fed to `decode_client_frame` and `access_bench_payload` never panic; every `Ok(ValidatedClientCommand::SubmitLoadJob(job))` satisfies all min/max constants.
8. **TypeScript Export Oracle:** `ts-rs` export test writes all 17 Phase 1 wire `.ts` files with zero errors, contains no `bigint` fields, preserves adjacently-tagged `snake_case` shapes, and checks parity if `web-ui/src/generated/protocol/` exists.
