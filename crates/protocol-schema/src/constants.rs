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
