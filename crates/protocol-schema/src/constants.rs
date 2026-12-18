//! Compile-time protocol versions and resource upper bounds.

/// Active wire protocol version for Phase 1 envelopes.
pub const PROTOCOL_VERSION: u16 = 1;

/// Maximum incoming WebSocket frame size in bytes (16 KiB).
pub const MAX_CLIENT_FRAME_BYTES: usize = 16_384;

/// Maximum outgoing WebSocket frame size in bytes (64 KiB).
pub const MAX_SERVER_FRAME_BYTES: usize = 65_536;

/// Maximum number of jobs waiting in the global multiplayer queue.
pub const MAX_QUEUE_DEPTH: u16 = 32;

/// Minimum logical concurrent workers allowed for a Load Arena job.
pub const MIN_LOAD_CONCURRENCY: u16 = 1;

/// Maximum logical concurrent workers allowed for a Load Arena job.
///
/// Downstream workload runners cap physical OS threads independently
/// to preserve Control-Plane headroom on 1-2 core hosts.
pub const MAX_LOAD_CONCURRENCY: u16 = 64;

/// Minimum duration in milliseconds for a Load Arena job.
pub const MIN_LOAD_DURATION_MS: u32 = 250;

/// Hard maximum execution duration in milliseconds (5 seconds).
pub const MAX_LOAD_DURATION_MS: u32 = 5_000;

/// Minimum benchmark payload size in bytes.
pub const MIN_LOAD_PAYLOAD_BYTES: u16 = 64;

/// Maximum benchmark payload size in bytes.
pub const MAX_LOAD_PAYLOAD_BYTES: u16 = 4_096;

/// Maximum byte length of a `TraceLogEvent.target` string.
pub const MAX_TRACE_TARGET_BYTES: usize = 64;

/// Maximum byte length of a `TraceLogEvent.message` string.
pub const MAX_TRACE_MESSAGE_BYTES: usize = 256;

/// Maximum byte length of a `ProtocolErrorFrame.detail` string.
pub const MAX_ERROR_DETAIL_BYTES: usize = 256;

/// Maximum number of tags in a `BenchPayload`.
pub const MAX_BENCH_TAGS: usize = 16;

/// Maximum byte length of each tag in a `BenchPayload`.
pub const MAX_BENCH_TAG_BYTES: usize = 32;

/// Maximum byte length of `BenchPayload.data`.
pub const MAX_BENCH_DATA_BYTES: usize = 4_096;

/// Maximum serialized `rkyv` archive size in bytes for `BenchPayload`.
pub const MAX_BENCH_ARCHIVE_BYTES: usize = 8_192;

/// Maximum IEEE-754 safe integer representable in JavaScript `number` (`2^53 - 1`).
pub const MAX_SAFE_JS_INT: u64 = (1u64 << 53) - 1;

/// Minimum worker threads allowed for Sympathy Lab False Sharing runs.
pub const SYMPATHY_MIN_THREADS: u16 = 2;

/// Maximum worker threads allowed for Sympathy Lab False Sharing runs.
pub const SYMPATHY_MAX_THREADS: u16 = 8;

/// Minimum atomic counter iterations per worker thread in False Sharing runs.
pub const SYMPATHY_MIN_ITERS_PER_THREAD: u64 = 1_000_000;

/// Maximum atomic counter iterations per worker thread in False Sharing runs.
pub const SYMPATHY_MAX_ITERS_PER_THREAD: u64 = 50_000_000;

/// Minimum entity slice count allowed for Sympathy Lab AoS vs. SoA runs.
pub const SYMPATHY_MIN_ENTITIES: u32 = 65_536;

/// Maximum entity slice count allowed for Sympathy Lab AoS vs. SoA runs (`262,144`).
pub const SYMPATHY_MAX_ENTITIES: u32 = 262_144;

/// Minimum full-slice scan passes allowed for Sympathy Lab AoS vs. SoA runs.
pub const SYMPATHY_MIN_PASSES: u16 = 1;

/// Maximum full-slice scan passes allowed for Sympathy Lab AoS vs. SoA runs.
pub const SYMPATHY_MAX_PASSES: u16 = 16;

/// Fair per-half execution cap in milliseconds for paired Sympathy Lab A/B runs.
pub const SYMPATHY_HALF_TIMEOUT_MS: u32 = 2_250;

/// Ceiling on fixed-point speedup multiplier (`100_000` == `1000.00x`).
pub const SYMPATHY_MAX_SPEEDUP_X100: u32 = 100_000;

/// Minimum printable-ASCII key byte length for Binary WAL entries.
pub const WAL_MIN_KEY_BYTES: usize = 1;

/// Maximum printable-ASCII key byte length for Binary WAL entries.
pub const WAL_MAX_KEY_BYTES: usize = 64;

/// Minimum printable-ASCII value byte length for Binary WAL entries.
pub const WAL_MIN_VALUE_BYTES: usize = 1;

/// Maximum printable-ASCII value byte length for Binary WAL entries.
pub const WAL_MAX_VALUE_BYTES: usize = 256;

/// Fixed binary header byte width (`crc32:4 + timestamp_ms:8 + key_len:2 + val_len:4`).
pub const WAL_FRAME_HEADER_BYTES: usize = 18;

/// Maximum encoded Binary WAL frame size in bytes (`18 + 64 + 256 = 338`).
pub const WAL_MAX_FRAME_BYTES: usize =
    WAL_FRAME_HEADER_BYTES + WAL_MAX_KEY_BYTES + WAL_MAX_VALUE_BYTES;

/// Maximum size in bytes of a single WAL segment file (`256 KiB`).
pub const WAL_SEGMENT_MAX_BYTES: u32 = 262_144;

/// Maximum number of retained WAL segment files (`8 x 256 KiB = 2 MiB` ceiling).
pub const WAL_MAX_SEGMENTS: u16 = 8;

/// Fixed Bloom filter bit-array width (`8,192` bits = `1 KiB`).
pub const WAL_BLOOM_BITS: u32 = 8_192;

/// Number of independent Bloom filter hash probes per key.
pub const WAL_BLOOM_HASHES: u8 = 5;

/// Maximum number of recent WAL frames included in a live `WalStateSnapshot`.
pub const WAL_RECENT_FRAMES_CAP: usize = 24;

/// Maximum number of replay trace steps returned by a fault simulation.
pub const WAL_MAX_REPLAY_STEPS: usize = 32;

/// Maximum hex-encoded string length for a single WAL frame (`338 * 2 = 676`).
pub const WAL_MAX_HEX_CHARS: usize = WAL_MAX_FRAME_BYTES * 2;

/// Fixed cluster node count for `04 Raft Chaos` (`Node 1` through `Node 5`).
pub const RAFT_NODE_COUNT: u8 = 5;

/// Strict majority quorum required for Raft leader election and log commits (`3` of `5`).
pub const RAFT_QUORUM_SIZE: u8 = 3;

/// Deterministic virtual clock step in milliseconds per simulation tick.
pub const RAFT_TICK_MS: u32 = 10;

/// Minimum randomized Raft election timeout in virtual milliseconds.
pub const RAFT_MIN_ELECTION_TIMEOUT_MS: u32 = 150;

/// Maximum randomized Raft election timeout in virtual milliseconds.
pub const RAFT_MAX_ELECTION_TIMEOUT_MS: u32 = 300;

/// Leader heartbeat cadence in virtual milliseconds.
pub const RAFT_HEARTBEAT_INTERVAL_MS: u32 = 50;

/// Base virtual network one-way link latency in milliseconds before injected delay/jitter.
pub const RAFT_BASE_LINK_LATENCY_MS: u32 = 20;

/// Maximum replicated log entries retained per Raft node before `RaftLogFull`.
pub const RAFT_MAX_LOG_ENTRIES: usize = 64;

/// Minimum printable-ASCII client command byte length for Raft proposals.
pub const RAFT_MIN_COMMAND_BYTES: usize = 1;

/// Maximum printable-ASCII client command byte length for Raft proposals.
pub const RAFT_MAX_COMMAND_BYTES: usize = 32;

/// Maximum in-flight packets held inside the virtual network router before deterministic overflow drops.
pub const RAFT_MAX_INFLIGHT_PACKETS: usize = 256;

/// Maximum in-flight packets serialized inside a single live `RaftStateSnapshot`.
pub const RAFT_SNAPSHOT_PACKETS_CAP: usize = 32;

/// Maximum recent consensus/fault events retained inside a live `RaftStateSnapshot`.
pub const RAFT_RECENT_EVENTS_CAP: usize = 48;

/// Maximum injected virtual network delay in milliseconds (`0..=1,000 ms`).
pub const RAFT_MAX_DELAY_MS: u32 = 1_000;

/// Maximum injected virtual packet drop rate percentage (`0..=50%`).
pub const RAFT_MAX_DROP_RATE_PCT: u8 = 50;

/// Minimum virtual simulation horizon for an isolated deterministic Raft replay (`100 ms`).
pub const RAFT_MIN_REPLAY_HORIZON_MS: u32 = 100;

/// Maximum virtual simulation horizon for an isolated deterministic Raft replay (`10,000 ms`).
pub const RAFT_MAX_REPLAY_HORIZON_MS: u32 = 10_000;

/// Maximum scheduled fault actions allowed in a single isolated replay or recorded live history.
pub const RAFT_MAX_REPLAY_ACTIONS: usize = 16;

/// Maximum trace events returned by an isolated deterministic Raft replay.
pub const RAFT_MAX_REPLAY_EVENTS: usize = 64;

/// Maximum byte length of a `RaftEventRecord.summary` string.
pub const RAFT_MAX_EVENT_SUMMARY_BYTES: usize = 128;

/// Maximum byte length of a `RaftActionAck.action_label` string.
pub const RAFT_MAX_ACTION_LABEL_BYTES: usize = 64;

/// Exact lowercase hex character length of a 64-bit Raft state digest (`16` hex chars).
pub const RAFT_DIGEST_HEX_LEN: usize = 16;

/// Default deterministic 64-bit seed used on server startup and baseline snapshots.
pub const RAFT_DEFAULT_SEED: u64 = 42_042;
