/**
 * Compile-time protocol constants mirrored from `crates/protocol-schema/src/constants.rs`.
 */
export const PROTOCOL_VERSION = 1;
export const MAX_CLIENT_FRAME_BYTES = 16_384;
export const MAX_SERVER_FRAME_BYTES = 65_536;
export const MAX_QUEUE_DEPTH = 32;

export const MIN_LOAD_CONCURRENCY = 1;
export const MAX_LOAD_CONCURRENCY = 64;

export const MIN_LOAD_DURATION_MS = 250;
export const MAX_LOAD_DURATION_MS = 5_000;

export const MIN_LOAD_PAYLOAD_BYTES = 64;
export const MAX_LOAD_PAYLOAD_BYTES = 4_096;

export const MAX_TRACE_TARGET_BYTES = 64;
export const MAX_TRACE_MESSAGE_BYTES = 256;
export const MAX_ERROR_DETAIL_BYTES = 256;

export const MAX_SAFE_JS_INT = Number.MAX_SAFE_INTEGER;

export const SYMPATHY_MIN_THREADS = 2;
export const SYMPATHY_MAX_THREADS = 8;
export const SYMPATHY_MIN_ITERS_PER_THREAD = 1_000_000;
export const SYMPATHY_MAX_ITERS_PER_THREAD = 50_000_000;
export const SYMPATHY_MIN_ENTITIES = 65_536;
export const SYMPATHY_MAX_ENTITIES = 262_144;
export const SYMPATHY_MIN_PASSES = 1;
export const SYMPATHY_MAX_PASSES = 16;
export const SYMPATHY_HALF_TIMEOUT_MS = 2_250;
export const SYMPATHY_MAX_SPEEDUP_X100 = 100_000;

export const WAL_MIN_KEY_BYTES = 1;
export const WAL_MAX_KEY_BYTES = 64;
export const WAL_MIN_VALUE_BYTES = 1;
export const WAL_MAX_VALUE_BYTES = 256;
export const WAL_FRAME_HEADER_BYTES = 18;
export const WAL_MAX_FRAME_BYTES = WAL_FRAME_HEADER_BYTES + WAL_MAX_KEY_BYTES + WAL_MAX_VALUE_BYTES;
export const WAL_SEGMENT_MAX_BYTES = 262_144;
export const WAL_MAX_SEGMENTS = 8;
export const WAL_BLOOM_BITS = 8_192;
export const WAL_BLOOM_HASHES = 5;
export const WAL_RECENT_FRAMES_CAP = 24;
export const WAL_MAX_REPLAY_STEPS = 32;
export const WAL_MAX_HEX_CHARS = WAL_MAX_FRAME_BYTES * 2;
