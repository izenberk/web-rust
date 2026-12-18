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
pub mod raft;
pub mod wal;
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
    MIN_LOAD_PAYLOAD_BYTES, PROTOCOL_VERSION, RAFT_BASE_LINK_LATENCY_MS, RAFT_DEFAULT_SEED,
    RAFT_DIGEST_HEX_LEN, RAFT_HEARTBEAT_INTERVAL_MS, RAFT_MAX_ACTION_LABEL_BYTES,
    RAFT_MAX_COMMAND_BYTES, RAFT_MAX_DELAY_MS, RAFT_MAX_DROP_RATE_PCT,
    RAFT_MAX_ELECTION_TIMEOUT_MS, RAFT_MAX_EVENT_SUMMARY_BYTES, RAFT_MAX_INFLIGHT_PACKETS,
    RAFT_MAX_LOG_ENTRIES, RAFT_MAX_REPLAY_ACTIONS, RAFT_MAX_REPLAY_EVENTS,
    RAFT_MAX_REPLAY_HORIZON_MS, RAFT_MIN_COMMAND_BYTES, RAFT_MIN_ELECTION_TIMEOUT_MS,
    RAFT_MIN_REPLAY_HORIZON_MS, RAFT_NODE_COUNT, RAFT_QUORUM_SIZE, RAFT_RECENT_EVENTS_CAP,
    RAFT_SNAPSHOT_PACKETS_CAP, RAFT_TICK_MS, SYMPATHY_HALF_TIMEOUT_MS, SYMPATHY_MAX_ENTITIES,
    SYMPATHY_MAX_ITERS_PER_THREAD, SYMPATHY_MAX_PASSES, SYMPATHY_MAX_SPEEDUP_X100,
    SYMPATHY_MAX_THREADS, SYMPATHY_MIN_ENTITIES, SYMPATHY_MIN_ITERS_PER_THREAD,
    SYMPATHY_MIN_PASSES, SYMPATHY_MIN_THREADS, WAL_BLOOM_BITS, WAL_BLOOM_HASHES,
    WAL_FRAME_HEADER_BYTES, WAL_MAX_FRAME_BYTES, WAL_MAX_HEX_CHARS, WAL_MAX_KEY_BYTES,
    WAL_MAX_REPLAY_STEPS, WAL_MAX_SEGMENTS, WAL_MAX_VALUE_BYTES, WAL_MIN_KEY_BYTES,
    WAL_MIN_VALUE_BYTES, WAL_RECENT_FRAMES_CAP, WAL_SEGMENT_MAX_BYTES,
};
pub use error::ProtocolError;
pub use raft::{
    RaftActionAck, RaftChaosAction, RaftEventKind, RaftEventRecord, RaftLogEntry, RaftNodeView,
    RaftPacketView, RaftReplayOutcome, RaftReplayRequest, RaftResetRequest, RaftRole, RaftRpcKind,
    RaftScenarioPreset, RaftScheduledFault, RaftStateSnapshot, ValidatedRaftAction,
    ValidatedRaftReplay, ValidatedRaftReset, ValidatedRaftScheduledFault,
};
pub use wal::{
    ValidatedWalAppend, ValidatedWalFaultSim, ValidatedWalInspectFrame, ValidatedWalLookup,
    WalAppendOutcome, WalAppendRequest, WalFaultKind, WalFaultSimRequest, WalFaultSimulation,
    WalFrameDetail, WalFrameSummary, WalInspectFrameRequest, WalLookupOutcome, WalLookupRequest,
    WalLookupStatus, WalReplayStep, WalReplayStepStatus, WalStateSnapshot, validate_ascii_field,
};
pub use wire::{
    ClientEnvelope, ClientMessage, ErrorCode, LatencyPercentilesUs, LoadBenchmarkMode,
    LoadJobRequest, LoadProgressTick, LoadRunSummary, ProtocolErrorFrame, QueueStatusSnapshot,
    RejectionCode, RunTerminationReason, ServerEnvelope, ServerMessage, SympathyExperimentMode,
    SympathyHalfMetrics, SympathyJobRequest, SympathyPhase, SympathyProgressTick,
    SympathyRunSummary, TelemetrySnapshot, TraceLevel, TraceLogEvent, ValidatedClientCommand,
    ValidatedLoadJob, ValidatedSympathyJob, decode_client_frame, encode_server_frame,
    validate_server_envelope,
};
