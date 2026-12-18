//! Phase 1 Control Plane <-> Browser WebSocket wire contracts and validation.

use std::io;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::constants::{
    MAX_CLIENT_FRAME_BYTES, MAX_ERROR_DETAIL_BYTES, MAX_LOAD_CONCURRENCY, MAX_LOAD_DURATION_MS,
    MAX_LOAD_PAYLOAD_BYTES, MAX_QUEUE_DEPTH, MAX_SAFE_JS_INT, MAX_SERVER_FRAME_BYTES,
    MAX_TRACE_MESSAGE_BYTES, MAX_TRACE_TARGET_BYTES, MIN_LOAD_CONCURRENCY, MIN_LOAD_DURATION_MS,
    MIN_LOAD_PAYLOAD_BYTES, PROTOCOL_VERSION, SYMPATHY_MAX_ENTITIES, SYMPATHY_MAX_ITERS_PER_THREAD,
    SYMPATHY_MAX_PASSES, SYMPATHY_MAX_SPEEDUP_X100, SYMPATHY_MAX_THREADS, SYMPATHY_MIN_ENTITIES,
    SYMPATHY_MIN_ITERS_PER_THREAD, SYMPATHY_MIN_PASSES, SYMPATHY_MIN_THREADS,
};
use crate::error::ProtocolError;
use crate::raft::{
    RaftActionAck, RaftChaosAction, RaftReplayOutcome, RaftReplayRequest, RaftResetRequest,
    RaftStateSnapshot, StrictRaftChaosAction, StrictRaftReplayRequest, ValidatedRaftAction,
    ValidatedRaftReplay, ValidatedRaftReset, validate_raft_action_ack,
    validate_raft_replay_outcome, validate_raft_snapshot,
};
use crate::wal::{
    ValidatedWalAppend, ValidatedWalFaultSim, ValidatedWalInspectFrame, ValidatedWalLookup,
    WalAppendOutcome, WalAppendRequest, WalFaultSimRequest, WalFaultSimulation, WalFrameDetail,
    WalInspectFrameRequest, WalLookupOutcome, WalLookupRequest, WalStateSnapshot,
    validate_wal_append_outcome, validate_wal_fault_sim, validate_wal_frame_detail,
    validate_wal_lookup_outcome, validate_wal_snapshot,
};

/// Top-level versioned envelope sent from Browser -> Control Plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ClientEnvelope {
    pub v: u16,
    pub msg: ClientMessage,
}

/// Client-initiated commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum ClientMessage {
    SubmitLoadJob(LoadJobRequest),
    SubmitSympathyJob(SympathyJobRequest),
    CancelQueuedJob {
        #[ts(type = "number")]
        job_id: u64,
    },
    Ping {
        #[ts(type = "number")]
        client_ts_ms: u64,
    },
    WalAppend(WalAppendRequest),
    WalLookup(WalLookupRequest),
    WalInspectFrame(WalInspectFrameRequest),
    WalSimulateFault(WalFaultSimRequest),
    RaftAction(RaftChaosAction),
    RaftReset(RaftResetRequest),
    RaftReplay(RaftReplayRequest),
}

/// Unvalidated Load Arena job parameters as decoded from client JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LoadJobRequest {
    pub mode: LoadBenchmarkMode,
    pub concurrency: u16,
    pub duration_ms: u32,
    pub payload_bytes: u16,
}

/// Supported Phase 1 Load Arena benchmark modes (single mode per queued run).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LoadBenchmarkMode {
    ContentionMutex,
    ContentionRwLock,
    ContentionLockFree,
    SerializationJson,
    SerializationRkyv,
}

/// Bounds-checked Load Arena job parameters.
///
/// Constructible only via [`TryFrom<LoadJobRequest>`], making out-of-range
/// parameters unrepresentable downstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedLoadJob {
    mode: LoadBenchmarkMode,
    concurrency: u16,
    duration_ms: u32,
    payload_bytes: u16,
}

impl ValidatedLoadJob {
    /// Selected benchmark mode.
    #[must_use]
    pub const fn mode(&self) -> LoadBenchmarkMode {
        self.mode
    }

    /// Validated logical worker concurrency (`MIN_LOAD_CONCURRENCY..=MAX_LOAD_CONCURRENCY`).
    #[must_use]
    pub const fn concurrency(&self) -> u16 {
        self.concurrency
    }

    /// Validated run duration in ms (`MIN_LOAD_DURATION_MS..=MAX_LOAD_DURATION_MS`).
    #[must_use]
    pub const fn duration_ms(&self) -> u32 {
        self.duration_ms
    }

    /// Validated payload size in bytes (`MIN_LOAD_PAYLOAD_BYTES..=MAX_LOAD_PAYLOAD_BYTES`).
    #[must_use]
    pub const fn payload_bytes(&self) -> u16 {
        self.payload_bytes
    }
}

impl TryFrom<LoadJobRequest> for ValidatedLoadJob {
    type Error = ProtocolError;

    fn try_from(req: LoadJobRequest) -> Result<Self, Self::Error> {
        if !(MIN_LOAD_CONCURRENCY..=MAX_LOAD_CONCURRENCY).contains(&req.concurrency) {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "concurrency",
                actual: u64::from(req.concurrency),
                min: u64::from(MIN_LOAD_CONCURRENCY),
                max: u64::from(MAX_LOAD_CONCURRENCY),
            });
        }
        if !(MIN_LOAD_DURATION_MS..=MAX_LOAD_DURATION_MS).contains(&req.duration_ms) {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "duration_ms",
                actual: u64::from(req.duration_ms),
                min: u64::from(MIN_LOAD_DURATION_MS),
                max: u64::from(MAX_LOAD_DURATION_MS),
            });
        }
        if !(MIN_LOAD_PAYLOAD_BYTES..=MAX_LOAD_PAYLOAD_BYTES).contains(&req.payload_bytes) {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "payload_bytes",
                actual: u64::from(req.payload_bytes),
                min: u64::from(MIN_LOAD_PAYLOAD_BYTES),
                max: u64::from(MAX_LOAD_PAYLOAD_BYTES),
            });
        }

        Ok(Self {
            mode: req.mode,
            concurrency: req.concurrency,
            duration_ms: req.duration_ms,
            payload_bytes: req.payload_bytes,
        })
    }
}

/// Supported Mechanical Sympathy Lab (Module 02) paired A/B experiments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SympathyExperimentMode {
    FalseSharing,
    AosVsSoa,
}

/// Active execution half inside a paired Mechanical Sympathy A/B run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SympathyPhase {
    Baseline,
    Optimized,
}

/// Unvalidated Sympathy Lab job parameters decoded from client JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SympathyJobRequest {
    FalseSharing {
        threads: u16,
        #[ts(type = "number")]
        iterations_per_thread: u64,
    },
    AosVsSoa {
        entity_count: u32,
        passes: u16,
    },
}

/// Bounds-checked Mechanical Sympathy Lab job parameters.
///
/// Constructible only via [`TryFrom<SympathyJobRequest>`], making out-of-range
/// parameters unrepresentable downstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatedSympathyJob {
    FalseSharing {
        threads: u16,
        iterations_per_thread: u64,
    },
    AosVsSoa {
        entity_count: u32,
        passes: u16,
    },
}

impl ValidatedSympathyJob {
    /// Experiment mode for this validated Sympathy Lab job.
    #[must_use]
    pub const fn mode(&self) -> SympathyExperimentMode {
        match self {
            Self::FalseSharing { .. } => SympathyExperimentMode::FalseSharing,
            Self::AosVsSoa { .. } => SympathyExperimentMode::AosVsSoa,
        }
    }

    /// Logical worker count requested by this job (`1` for single-threaded AoS vs. SoA).
    #[must_use]
    pub const fn requested_threads(&self) -> u16 {
        match self {
            Self::FalseSharing { threads, .. } => *threads,
            Self::AosVsSoa { .. } => 1,
        }
    }
}

impl TryFrom<SympathyJobRequest> for ValidatedSympathyJob {
    type Error = ProtocolError;

    fn try_from(req: SympathyJobRequest) -> Result<Self, Self::Error> {
        match req {
            SympathyJobRequest::FalseSharing {
                threads,
                iterations_per_thread,
            } => {
                if !(SYMPATHY_MIN_THREADS..=SYMPATHY_MAX_THREADS).contains(&threads) {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "threads",
                        actual: u64::from(threads),
                        min: u64::from(SYMPATHY_MIN_THREADS),
                        max: u64::from(SYMPATHY_MAX_THREADS),
                    });
                }
                if !(SYMPATHY_MIN_ITERS_PER_THREAD..=SYMPATHY_MAX_ITERS_PER_THREAD)
                    .contains(&iterations_per_thread)
                {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "iterations_per_thread",
                        actual: iterations_per_thread,
                        min: SYMPATHY_MIN_ITERS_PER_THREAD,
                        max: SYMPATHY_MAX_ITERS_PER_THREAD,
                    });
                }
                Ok(Self::FalseSharing {
                    threads,
                    iterations_per_thread,
                })
            }
            SympathyJobRequest::AosVsSoa {
                entity_count,
                passes,
            } => {
                if !(SYMPATHY_MIN_ENTITIES..=SYMPATHY_MAX_ENTITIES).contains(&entity_count) {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "entity_count",
                        actual: u64::from(entity_count),
                        min: u64::from(SYMPATHY_MIN_ENTITIES),
                        max: u64::from(SYMPATHY_MAX_ENTITIES),
                    });
                }
                if !(SYMPATHY_MIN_PASSES..=SYMPATHY_MAX_PASSES).contains(&passes) {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "passes",
                        actual: u64::from(passes),
                        min: u64::from(SYMPATHY_MIN_PASSES),
                        max: u64::from(SYMPATHY_MAX_PASSES),
                    });
                }
                Ok(Self::AosVsSoa {
                    entity_count,
                    passes,
                })
            }
        }
    }
}

/// Validated client command returned by [`decode_client_frame`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedClientCommand {
    SubmitLoadJob(ValidatedLoadJob),
    SubmitSympathyJob(ValidatedSympathyJob),
    CancelQueuedJob { job_id: u64 },
    Ping { client_ts_ms: u64 },
    WalAppend(ValidatedWalAppend),
    WalLookup(ValidatedWalLookup),
    WalInspectFrame(ValidatedWalInspectFrame),
    WalSimulateFault(ValidatedWalFaultSim),
    RaftAction(ValidatedRaftAction),
    RaftReset(ValidatedRaftReset),
    RaftReplay(ValidatedRaftReplay),
}

/// Top-level versioned envelope sent from Control Plane -> Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ServerEnvelope {
    pub v: u16,
    #[ts(type = "number")]
    pub seq: u64,
    #[ts(type = "number")]
    pub ts_ms: u64,
    pub msg: ServerMessage,
}

/// Server-emitted Phase 1 messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum ServerMessage {
    Pong {
        #[ts(type = "number")]
        client_ts_ms: u64,
        #[ts(type = "number")]
        server_ts_ms: u64,
    },
    TelemetryTick(TelemetrySnapshot),
    QueueStatus(QueueStatusSnapshot),
    JobAccepted {
        #[ts(type = "number")]
        job_id: u64,
        queue_position: u16,
    },
    JobCancelled {
        #[ts(type = "number")]
        job_id: u64,
    },
    JobRejected {
        code: RejectionCode,
        retry_after_ms: Option<u32>,
    },
    LoadProgress(LoadProgressTick),
    LoadCompleted(LoadRunSummary),
    SympathyProgress(SympathyProgressTick),
    SympathyCompleted(SympathyRunSummary),
    WalSnapshot(WalStateSnapshot),
    WalAppendResult(WalAppendOutcome),
    WalLookupResult(WalLookupOutcome),
    WalFrameInspection(WalFrameDetail),
    WalFaultResult(WalFaultSimulation),
    RaftSnapshot(RaftStateSnapshot),
    RaftActionResult(RaftActionAck),
    RaftReplayResult(RaftReplayOutcome),
    TraceEvent(TraceLogEvent),
    ServerError(ProtocolErrorFrame),
}

/// 100 ms runtime telemetry snapshot for the Always-On HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TelemetrySnapshot {
    #[ts(type = "number")]
    pub heap_in_use_bytes: u64,
    #[ts(type = "number | null")]
    pub rss_bytes: Option<u64>,
    #[ts(type = "number")]
    pub alloc_ops_per_sec: u64,
    #[ts(type = "number")]
    pub dealloc_ops_per_sec: u64,
    pub active_workload_tasks: u32,
    pub connected_peers: u32,
    #[ts(type = "number")]
    pub uptime_ms: u64,
}

/// Global multiplayer queue & spectator state snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueueStatusSnapshot {
    #[ts(type = "number | null")]
    pub active_job_id: Option<u64>,
    pub active_mode: Option<LoadBenchmarkMode>,
    #[serde(default)]
    pub active_sympathy_mode: Option<SympathyExperimentMode>,
    pub queued_count: u16,
    pub max_queue_depth: u16,
    pub spectator_count: u32,
    #[ts(type = "number | null")]
    pub your_job_id: Option<u64>,
    pub your_position: Option<u16>,
}

/// Tail-latency percentiles in microseconds (`p50 <= p95 <= p99 <= p999 <= max`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LatencyPercentilesUs {
    #[ts(type = "number")]
    pub p50_us: u64,
    #[ts(type = "number")]
    pub p95_us: u64,
    #[ts(type = "number")]
    pub p99_us: u64,
    #[ts(type = "number")]
    pub p999_us: u64,
    #[ts(type = "number")]
    pub max_us: u64,
}

/// Live streaming progress update during an active Load Arena run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LoadProgressTick {
    #[ts(type = "number")]
    pub job_id: u64,
    pub mode: LoadBenchmarkMode,
    pub elapsed_ms: u32,
    #[ts(type = "number")]
    pub total_ops: u64,
    #[ts(type = "number")]
    pub ops_per_sec: u64,
    pub latency: LatencyPercentilesUs,
}

/// Final summary published when a Load Arena run finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LoadRunSummary {
    #[ts(type = "number")]
    pub job_id: u64,
    pub mode: LoadBenchmarkMode,
    pub elapsed_ms: u32,
    pub terminated_reason: RunTerminationReason,
    #[ts(type = "number")]
    pub total_ops: u64,
    #[ts(type = "number")]
    pub ops_per_sec: u64,
    pub latency: LatencyPercentilesUs,
    #[ts(type = "number")]
    pub alloc_bytes_delta: i64,
    #[ts(type = "number")]
    pub alloc_count_delta: u64,
}

/// Measured metrics for one half (Baseline or Optimized) of a Sympathy Lab paired A/B run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SympathyHalfMetrics {
    #[ts(type = "number")]
    pub elapsed_us: u64,
    #[ts(type = "number")]
    pub total_ops: u64,
    #[ts(type = "number")]
    pub ops_per_sec: u64,
    /// Nanoseconds per operation scaled by `100` (e.g., `125` == `1.25 ns/op`).
    #[ts(type = "number")]
    pub ns_per_op_x100: u64,
    /// Total bytes logically streamed or touched by the benchmark kernel.
    #[ts(type = "number")]
    pub bytes_processed: u64,
    /// Useful bytes per 64-byte cache line fetched (`1..=100`).
    pub cache_line_util_pct: u8,
    /// Anti-elision deterministic reduction digest (clamped to `MAX_SAFE_JS_INT`).
    #[ts(type = "number")]
    pub checksum: u64,
    pub terminated_reason: RunTerminationReason,
}

/// Live streaming progress tick emitted during an active Sympathy Lab run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SympathyProgressTick {
    #[ts(type = "number")]
    pub job_id: u64,
    pub mode: SympathyExperimentMode,
    pub phase: SympathyPhase,
    pub elapsed_ms: u32,
    pub progress_pct: u8,
    #[ts(type = "number")]
    pub ops_completed: u64,
}

/// Final paired A/B summary published when a Mechanical Sympathy Lab run completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SympathyRunSummary {
    #[ts(type = "number")]
    pub job_id: u64,
    pub mode: SympathyExperimentMode,
    pub effective_threads: u16,
    pub host_available_parallelism: u16,
    pub elapsed_ms: u32,
    pub terminated_reason: RunTerminationReason,
    pub baseline: SympathyHalfMetrics,
    pub optimized: SympathyHalfMetrics,
    /// `baseline.ns_per_op_x100 / optimized.ns_per_op_x100` scaled by `100` (e.g. `425` == `4.25x`).
    pub speedup_x100: u32,
    #[ts(type = "number")]
    pub alloc_bytes_delta: i64,
    #[ts(type = "number")]
    pub alloc_count_delta: u64,
}

/// Why an active Load Arena run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RunTerminationReason {
    Completed,
    TimeoutClamped,
    /// Reserved for server shutdown or forced stop; mid-run requester disconnect
    /// finishes normally for spectators.
    Cancelled,
}

/// Severity level for entries in the Live Trace Drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TraceLevel {
    Info,
    Warn,
    Error,
}

/// Bounded structured trace event streamed to the Live Trace Drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TraceLogEvent {
    #[ts(type = "number")]
    pub ts_us: u64,
    pub level: TraceLevel,
    pub target: String,
    pub message: String,
}

/// Reason a job submission or cancellation request was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RejectionCode {
    QueueFull,
    RateLimited,
    ClientAlreadyQueued,
    JobNotCancellable,
    InvalidRequest,
    ServerBusy,
    WalNotFound,
    RaftNoLeader,
    RaftLogFull,
}

/// Wire-level error code sent inside [`ProtocolErrorFrame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    FrameTooLarge,
    UnsupportedVersion,
    MalformedJson,
    OutOfBounds,
    SlowConsumer,
    InternalEncodingError,
}

/// Structured protocol error frame sent to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProtocolErrorFrame {
    pub code: ErrorCode,
    pub detail: String,
}

#[derive(Deserialize)]
struct VersionHeader {
    v: u16,
}

/// Strict ingress mirror keeping `deny_unknown_fields` on every client enum variant
/// without triggering `ts-rs` 10 enum-attribute parser warnings.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictClientEnvelope {
    v: u16,
    msg: StrictClientMessage,
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum StrictSympathyJobRequest {
    FalseSharing {
        threads: u16,
        iterations_per_thread: u64,
    },
    AosVsSoa {
        entity_count: u32,
        passes: u16,
    },
}

impl From<StrictSympathyJobRequest> for SympathyJobRequest {
    fn from(value: StrictSympathyJobRequest) -> Self {
        match value {
            StrictSympathyJobRequest::FalseSharing {
                threads,
                iterations_per_thread,
            } => Self::FalseSharing {
                threads,
                iterations_per_thread,
            },
            StrictSympathyJobRequest::AosVsSoa {
                entity_count,
                passes,
            } => Self::AosVsSoa {
                entity_count,
                passes,
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    content = "payload",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum StrictClientMessage {
    SubmitLoadJob(LoadJobRequest),
    SubmitSympathyJob(StrictSympathyJobRequest),
    CancelQueuedJob { job_id: u64 },
    Ping { client_ts_ms: u64 },
    WalAppend(WalAppendRequest),
    WalLookup(WalLookupRequest),
    WalInspectFrame(WalInspectFrameRequest),
    WalSimulateFault(WalFaultSimRequest),
    RaftAction(StrictRaftChaosAction),
    RaftReset(RaftResetRequest),
    RaftReplay(StrictRaftReplayRequest),
}

/// Decodes and validates an incoming client WebSocket frame in strict fail-closed order.
///
/// 1. Enforces `raw.len() <= MAX_CLIENT_FRAME_BYTES` before any UTF-8 check or allocation.
/// 2. Validates UTF-8.
/// 3. Peeks envelope version header (`v: u16`) and checks `v == PROTOCOL_VERSION`.
/// 4. Deserializes strictly with `deny_unknown_fields`.
/// 5. Validates semantic parameter bounds and JS safe-integer ceilings.
pub fn decode_client_frame(raw: &[u8]) -> Result<ValidatedClientCommand, ProtocolError> {
    if raw.len() > MAX_CLIENT_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            actual: raw.len(),
            max: MAX_CLIENT_FRAME_BYTES,
        });
    }

    let text = std::str::from_utf8(raw).map_err(|_| ProtocolError::InvalidUtf8)?;

    let header: VersionHeader =
        serde_json::from_str(text).map_err(|_| ProtocolError::MalformedJson)?;
    if header.v != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion {
            actual: header.v,
            expected: PROTOCOL_VERSION,
        });
    }

    let env: StrictClientEnvelope =
        serde_json::from_str(text).map_err(|_| ProtocolError::MalformedJson)?;
    if env.v != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion {
            actual: env.v,
            expected: PROTOCOL_VERSION,
        });
    }

    match env.msg {
        StrictClientMessage::SubmitLoadJob(req) => Ok(ValidatedClientCommand::SubmitLoadJob(
            ValidatedLoadJob::try_from(req)?,
        )),
        StrictClientMessage::SubmitSympathyJob(req) => {
            let public_req = SympathyJobRequest::from(req);
            Ok(ValidatedClientCommand::SubmitSympathyJob(
                ValidatedSympathyJob::try_from(public_req)?,
            ))
        }
        StrictClientMessage::CancelQueuedJob { job_id } => {
            check_safe_u64("job_id", job_id)?;
            Ok(ValidatedClientCommand::CancelQueuedJob { job_id })
        }
        StrictClientMessage::Ping { client_ts_ms } => {
            check_safe_u64("client_ts_ms", client_ts_ms)?;
            Ok(ValidatedClientCommand::Ping { client_ts_ms })
        }
        StrictClientMessage::WalAppend(req) => Ok(ValidatedClientCommand::WalAppend(
            ValidatedWalAppend::try_from(req)?,
        )),
        StrictClientMessage::WalLookup(req) => Ok(ValidatedClientCommand::WalLookup(
            ValidatedWalLookup::try_from(req)?,
        )),
        StrictClientMessage::WalInspectFrame(req) => Ok(ValidatedClientCommand::WalInspectFrame(
            ValidatedWalInspectFrame::try_from(req)?,
        )),
        StrictClientMessage::WalSimulateFault(req) => Ok(ValidatedClientCommand::WalSimulateFault(
            ValidatedWalFaultSim::try_from(req)?,
        )),
        StrictClientMessage::RaftAction(req) => Ok(ValidatedClientCommand::RaftAction(
            ValidatedRaftAction::try_from(RaftChaosAction::from(req))?,
        )),
        StrictClientMessage::RaftReset(req) => Ok(ValidatedClientCommand::RaftReset(
            ValidatedRaftReset::try_from(req)?,
        )),
        StrictClientMessage::RaftReplay(req) => Ok(ValidatedClientCommand::RaftReplay(
            ValidatedRaftReplay::try_from(RaftReplayRequest::from(req))?,
        )),
    }
}

/// Validates all invariants, cross-field consistency, safe-integer ceilings, and
/// field bounds on a [`ServerEnvelope`] prior to encoding.
pub fn validate_server_envelope(env: &ServerEnvelope) -> Result<(), ProtocolError> {
    if env.v != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion {
            actual: env.v,
            expected: PROTOCOL_VERSION,
        });
    }
    check_safe_u64("seq", env.seq)?;
    check_safe_u64("ts_ms", env.ts_ms)?;

    match &env.msg {
        ServerMessage::Pong {
            client_ts_ms,
            server_ts_ms,
        } => {
            check_safe_u64("client_ts_ms", *client_ts_ms)?;
            check_safe_u64("server_ts_ms", *server_ts_ms)?;
            Ok(())
        }
        ServerMessage::TelemetryTick(t) => {
            check_safe_u64("heap_in_use_bytes", t.heap_in_use_bytes)?;
            if let Some(rss) = t.rss_bytes {
                check_safe_u64("rss_bytes", rss)?;
            }
            check_safe_u64("alloc_ops_per_sec", t.alloc_ops_per_sec)?;
            check_safe_u64("dealloc_ops_per_sec", t.dealloc_ops_per_sec)?;
            check_safe_u64("uptime_ms", t.uptime_ms)?;
            Ok(())
        }
        ServerMessage::QueueStatus(q) => {
            if let Some(id) = q.active_job_id {
                check_safe_u64("active_job_id", id)?;
            }
            if let Some(id) = q.your_job_id {
                check_safe_u64("your_job_id", id)?;
            }
            if q.max_queue_depth > MAX_QUEUE_DEPTH {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "max_queue_depth",
                    actual: u64::from(q.max_queue_depth),
                    min: 0,
                    max: u64::from(MAX_QUEUE_DEPTH),
                });
            }
            if q.queued_count > q.max_queue_depth {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "queued_count",
                    actual: u64::from(q.queued_count),
                    min: 0,
                    max: u64::from(q.max_queue_depth),
                });
            }
            if q.active_mode.is_some() && q.active_sympathy_mode.is_some() {
                return Err(ProtocolError::InvalidQueueState);
            }
            let has_active_mode = q.active_mode.is_some() || q.active_sympathy_mode.is_some();
            if q.active_job_id.is_some() != has_active_mode {
                return Err(ProtocolError::InvalidQueueState);
            }
            if q.your_job_id.is_some() != q.your_position.is_some() {
                return Err(ProtocolError::InvalidQueueState);
            }
            if let Some(pos) = q.your_position {
                if pos == 0 && q.active_job_id.is_none() {
                    return Err(ProtocolError::InvalidQueueState);
                }
                if pos > q.queued_count {
                    return Err(ProtocolError::InvalidQueueState);
                }
            }
            Ok(())
        }
        ServerMessage::JobAccepted {
            job_id,
            queue_position,
        } => {
            check_safe_u64("job_id", *job_id)?;
            if *queue_position > MAX_QUEUE_DEPTH {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "queue_position",
                    actual: u64::from(*queue_position),
                    min: 0,
                    max: u64::from(MAX_QUEUE_DEPTH),
                });
            }
            Ok(())
        }
        ServerMessage::JobCancelled { job_id } => {
            check_safe_u64("job_id", *job_id)?;
            Ok(())
        }
        ServerMessage::JobRejected { .. } => Ok(()),
        ServerMessage::LoadProgress(p) => {
            check_safe_u64("job_id", p.job_id)?;
            check_safe_u64("total_ops", p.total_ops)?;
            check_safe_u64("ops_per_sec", p.ops_per_sec)?;
            validate_latency(&p.latency)?;
            if p.elapsed_ms > MAX_LOAD_DURATION_MS {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "elapsed_ms",
                    actual: u64::from(p.elapsed_ms),
                    min: 0,
                    max: u64::from(MAX_LOAD_DURATION_MS),
                });
            }
            Ok(())
        }
        ServerMessage::LoadCompleted(s) => {
            check_safe_u64("job_id", s.job_id)?;
            check_safe_u64("total_ops", s.total_ops)?;
            check_safe_u64("ops_per_sec", s.ops_per_sec)?;
            check_safe_i64("alloc_bytes_delta", s.alloc_bytes_delta)?;
            check_safe_u64("alloc_count_delta", s.alloc_count_delta)?;
            validate_latency(&s.latency)?;
            if s.elapsed_ms > MAX_LOAD_DURATION_MS {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "elapsed_ms",
                    actual: u64::from(s.elapsed_ms),
                    min: 0,
                    max: u64::from(MAX_LOAD_DURATION_MS),
                });
            }
            Ok(())
        }
        ServerMessage::SympathyProgress(p) => {
            check_safe_u64("job_id", p.job_id)?;
            check_safe_u64("ops_completed", p.ops_completed)?;
            if p.elapsed_ms > MAX_LOAD_DURATION_MS {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "elapsed_ms",
                    actual: u64::from(p.elapsed_ms),
                    min: 0,
                    max: u64::from(MAX_LOAD_DURATION_MS),
                });
            }
            if p.progress_pct > 100 {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "progress_pct",
                    actual: u64::from(p.progress_pct),
                    min: 0,
                    max: 100,
                });
            }
            Ok(())
        }
        ServerMessage::SympathyCompleted(s) => {
            check_safe_u64("job_id", s.job_id)?;
            check_safe_i64("alloc_bytes_delta", s.alloc_bytes_delta)?;
            check_safe_u64("alloc_count_delta", s.alloc_count_delta)?;
            if s.effective_threads == 0 || s.effective_threads > SYMPATHY_MAX_THREADS {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "effective_threads",
                    actual: u64::from(s.effective_threads),
                    min: 1,
                    max: u64::from(SYMPATHY_MAX_THREADS),
                });
            }
            if s.host_available_parallelism == 0 {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "host_available_parallelism",
                    actual: 0,
                    min: 1,
                    max: u64::from(u16::MAX),
                });
            }
            if s.elapsed_ms > MAX_LOAD_DURATION_MS {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "elapsed_ms",
                    actual: u64::from(s.elapsed_ms),
                    min: 0,
                    max: u64::from(MAX_LOAD_DURATION_MS),
                });
            }
            if s.speedup_x100 > SYMPATHY_MAX_SPEEDUP_X100 {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "speedup_x100",
                    actual: u64::from(s.speedup_x100),
                    min: 0,
                    max: u64::from(SYMPATHY_MAX_SPEEDUP_X100),
                });
            }
            validate_sympathy_half(&s.baseline)?;
            validate_sympathy_half(&s.optimized)?;
            Ok(())
        }
        ServerMessage::WalSnapshot(s) => validate_wal_snapshot(s),
        ServerMessage::WalAppendResult(a) => validate_wal_append_outcome(a),
        ServerMessage::WalLookupResult(l) => validate_wal_lookup_outcome(l),
        ServerMessage::WalFrameInspection(d) => validate_wal_frame_detail(d),
        ServerMessage::WalFaultResult(f) => validate_wal_fault_sim(f),
        ServerMessage::RaftSnapshot(s) => validate_raft_snapshot(s),
        ServerMessage::RaftActionResult(a) => validate_raft_action_ack(a),
        ServerMessage::RaftReplayResult(r) => validate_raft_replay_outcome(r),
        ServerMessage::TraceEvent(t) => {
            check_safe_u64("ts_us", t.ts_us)?;
            if t.target.len() > MAX_TRACE_TARGET_BYTES {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "target",
                    actual: t.target.len() as u64,
                    min: 0,
                    max: MAX_TRACE_TARGET_BYTES as u64,
                });
            }
            if t.message.len() > MAX_TRACE_MESSAGE_BYTES {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "message",
                    actual: t.message.len() as u64,
                    min: 0,
                    max: MAX_TRACE_MESSAGE_BYTES as u64,
                });
            }
            Ok(())
        }
        ServerMessage::ServerError(e) => {
            if e.detail.len() > MAX_ERROR_DETAIL_BYTES {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "detail",
                    actual: e.detail.len() as u64,
                    min: 0,
                    max: MAX_ERROR_DETAIL_BYTES as u64,
                });
            }
            Ok(())
        }
    }
}

/// Validates and serializes a [`ServerEnvelope`] into a caller-reusable buffer `out`.
///
/// Clears `out` before writing and enforces [`MAX_SERVER_FRAME_BYTES`] through a
/// bounded writer so `out` never allocates past `64 KiB` on oversize frames.
pub fn encode_server_frame(env: &ServerEnvelope, out: &mut Vec<u8>) -> Result<(), ProtocolError> {
    encode_server_frame_with_cap(env, out, MAX_SERVER_FRAME_BYTES)
}

fn encode_server_frame_with_cap(
    env: &ServerEnvelope,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<(), ProtocolError> {
    out.clear();
    validate_server_envelope(env)?;

    let mut writer = BoundedWriter {
        buf: out,
        max: max_bytes,
        overflow_len: None,
    };

    if serde_json::to_writer(&mut writer, env).is_err() {
        let overflow = writer.overflow_len;
        writer.buf.clear();
        return match overflow {
            Some(actual) => Err(ProtocolError::FrameTooLarge {
                actual,
                max: max_bytes,
            }),
            None => Err(ProtocolError::SerializationFailed),
        };
    }

    Ok(())
}

struct BoundedWriter<'a> {
    buf: &'a mut Vec<u8>,
    max: usize,
    overflow_len: Option<usize>,
}

impl io::Write for BoundedWriter<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let new_len = self.buf.len().saturating_add(data.len());
        if new_len > self.max {
            self.overflow_len = Some(new_len);
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "server frame cap exceeded",
            ));
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn check_safe_u64(field: &'static str, value: u64) -> Result<(), ProtocolError> {
    if value > MAX_SAFE_JS_INT {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: value,
            min: 0,
            max: MAX_SAFE_JS_INT,
        });
    }
    Ok(())
}

fn check_safe_i64(field: &'static str, value: i64) -> Result<(), ProtocolError> {
    if value.unsigned_abs() > MAX_SAFE_JS_INT {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: value.unsigned_abs(),
            min: 0,
            max: MAX_SAFE_JS_INT,
        });
    }
    Ok(())
}

fn validate_latency(latency: &LatencyPercentilesUs) -> Result<(), ProtocolError> {
    check_safe_u64("p50_us", latency.p50_us)?;
    check_safe_u64("p95_us", latency.p95_us)?;
    check_safe_u64("p99_us", latency.p99_us)?;
    check_safe_u64("p999_us", latency.p999_us)?;
    check_safe_u64("max_us", latency.max_us)?;

    let ordered = latency.p50_us <= latency.p95_us
        && latency.p95_us <= latency.p99_us
        && latency.p99_us <= latency.p999_us
        && latency.p999_us <= latency.max_us;
    if !ordered {
        return Err(ProtocolError::InvalidLatencyOrder);
    }
    Ok(())
}

fn validate_sympathy_half(half: &SympathyHalfMetrics) -> Result<(), ProtocolError> {
    check_safe_u64("elapsed_us", half.elapsed_us)?;
    check_safe_u64("total_ops", half.total_ops)?;
    check_safe_u64("ops_per_sec", half.ops_per_sec)?;
    check_safe_u64("ns_per_op_x100", half.ns_per_op_x100)?;
    check_safe_u64("bytes_processed", half.bytes_processed)?;
    check_safe_u64("checksum", half.checksum)?;
    if half.cache_line_util_pct == 0 || half.cache_line_util_pct > 100 {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "cache_line_util_pct",
            actual: u64::from(half.cache_line_util_pct),
            min: 1,
            max: 100,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_writer_stops_before_exceeding_cap_and_clears_buffer() {
        let env = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: 1,
            ts_ms: 100,
            msg: ServerMessage::Pong {
                client_ts_ms: 90,
                server_ts_ms: 100,
            },
        };
        let mut out = Vec::with_capacity(16);
        let res = encode_server_frame_with_cap(&env, &mut out, 16);
        assert!(matches!(
            res,
            Err(ProtocolError::FrameTooLarge { max: 16, .. })
        ));
        assert!(out.is_empty());
        assert!(
            out.capacity() <= 16,
            "bounded writer must not grow buffer past cap"
        );
    }
}
