//! Shared Phase 1 wire protocol contracts, validation, and zero-copy `rkyv` benchmark schemas.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod bench;
pub mod constants;
pub mod error;
pub mod wire;

pub use bench::{
    ArchivedBenchPayload, BenchPayload, access_bench_payload, archive_bench_payload,
    validate_bench_payload,
};
pub use constants::{
    MAX_BENCH_ARCHIVE_BYTES, MAX_BENCH_DATA_BYTES, MAX_BENCH_TAG_BYTES, MAX_BENCH_TAGS,
    MAX_CLIENT_FRAME_BYTES, MAX_ERROR_DETAIL_BYTES, MAX_LOAD_CONCURRENCY, MAX_LOAD_DURATION_MS,
    MAX_LOAD_PAYLOAD_BYTES, MAX_QUEUE_DEPTH, MAX_SAFE_JS_INT, MAX_SERVER_FRAME_BYTES,
    MAX_TRACE_MESSAGE_BYTES, MAX_TRACE_TARGET_BYTES, MIN_LOAD_CONCURRENCY, MIN_LOAD_DURATION_MS,
    MIN_LOAD_PAYLOAD_BYTES, PROTOCOL_VERSION,
};
pub use error::ProtocolError;
pub use wire::{
    ClientEnvelope, ClientMessage, ErrorCode, LatencyPercentilesUs, LoadBenchmarkMode,
    LoadJobRequest, LoadProgressTick, LoadRunSummary, ProtocolErrorFrame, QueueStatusSnapshot,
    RejectionCode, RunTerminationReason, ServerEnvelope, ServerMessage, TelemetrySnapshot,
    TraceLevel, TraceLogEvent, ValidatedClientCommand, ValidatedLoadJob, decode_client_frame,
    encode_server_frame, validate_server_envelope,
};
