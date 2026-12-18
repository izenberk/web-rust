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
