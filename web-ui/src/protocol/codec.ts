import type { ClientEnvelope } from "../generated/protocol/ClientEnvelope";
import type { ClientMessage } from "../generated/protocol/ClientMessage";
import type { ErrorCode } from "../generated/protocol/ErrorCode";
import type { LatencyPercentilesUs } from "../generated/protocol/LatencyPercentilesUs";
import type { LoadBenchmarkMode } from "../generated/protocol/LoadBenchmarkMode";
import type { LoadJobRequest } from "../generated/protocol/LoadJobRequest";
import type { LoadProgressTick } from "../generated/protocol/LoadProgressTick";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import type { ProtocolErrorFrame } from "../generated/protocol/ProtocolErrorFrame";
import type { QueueStatusSnapshot } from "../generated/protocol/QueueStatusSnapshot";
import type { RejectionCode } from "../generated/protocol/RejectionCode";
import type { RunTerminationReason } from "../generated/protocol/RunTerminationReason";
import type { ServerEnvelope } from "../generated/protocol/ServerEnvelope";
import type { ServerMessage } from "../generated/protocol/ServerMessage";
import type { SympathyExperimentMode } from "../generated/protocol/SympathyExperimentMode";
import type { SympathyHalfMetrics } from "../generated/protocol/SympathyHalfMetrics";
import type { SympathyJobRequest } from "../generated/protocol/SympathyJobRequest";
import type { SympathyPhase } from "../generated/protocol/SympathyPhase";
import type { SympathyProgressTick } from "../generated/protocol/SympathyProgressTick";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import type { TelemetrySnapshot } from "../generated/protocol/TelemetrySnapshot";
import type { TraceLevel } from "../generated/protocol/TraceLevel";
import type { TraceLogEvent } from "../generated/protocol/TraceLogEvent";
import {
  MAX_CLIENT_FRAME_BYTES,
  MAX_ERROR_DETAIL_BYTES,
  MAX_LOAD_CONCURRENCY,
  MAX_LOAD_DURATION_MS,
  MAX_LOAD_PAYLOAD_BYTES,
  MAX_QUEUE_DEPTH,
  MAX_SAFE_JS_INT,
  MAX_SERVER_FRAME_BYTES,
  MAX_TRACE_MESSAGE_BYTES,
  MAX_TRACE_TARGET_BYTES,
  MIN_LOAD_CONCURRENCY,
  MIN_LOAD_DURATION_MS,
  MIN_LOAD_PAYLOAD_BYTES,
  PROTOCOL_VERSION,
  SYMPATHY_MAX_ENTITIES,
  SYMPATHY_MAX_ITERS_PER_THREAD,
  SYMPATHY_MAX_PASSES,
  SYMPATHY_MAX_SPEEDUP_X100,
  SYMPATHY_MAX_THREADS,
  SYMPATHY_MIN_ENTITIES,
  SYMPATHY_MIN_ITERS_PER_THREAD,
  SYMPATHY_MIN_PASSES,
  SYMPATHY_MIN_THREADS,
} from "./constants";
import {
  parseRaftActionAck,
  parseRaftReplayOutcome,
  parseRaftStateSnapshot,
  validateRaftChaosAction,
  validateRaftReplayRequest,
  validateRaftResetRequest,
} from "./raftCodec";
import {
  parseWalAppendOutcome,
  parseWalFaultSimulation,
  parseWalFrameDetail,
  parseWalLookupOutcome,
  parseWalStateSnapshot,
  validateWalAppendRequest,
  validateWalFaultSimRequest,
  validateWalInspectFrameRequest,
  validateWalLookupRequest,
} from "./walCodec";

export {
  validateRaftChaosAction,
  validateRaftReplayRequest,
  validateRaftResetRequest,
  validateWalAppendRequest,
  validateWalFaultSimRequest,
  validateWalInspectFrameRequest,
  validateWalLookupRequest,
};

export type CodecErrorCode =
  | "frame_too_large"
  | "malformed_json"
  | "unsupported_version"
  | "invalid_schema"
  | "out_of_bounds"
  | "invalid_latency_order";

export interface CodecError {
  readonly code: CodecErrorCode;
  readonly detail: string;
}

export type Result<T, E> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly error: E };

const textEncoder = new TextEncoder();

const LOAD_MODES = new Set<LoadBenchmarkMode>([
  "contention_mutex",
  "contention_rw_lock",
  "contention_lock_free",
  "serialization_json",
  "serialization_rkyv",
]);

const SYMPATHY_MODES = new Set<SympathyExperimentMode>(["false_sharing", "aos_vs_soa"]);
const SYMPATHY_PHASES = new Set<SympathyPhase>(["baseline", "optimized"]);

const TERMINATION_REASONS = new Set<RunTerminationReason>([
  "completed",
  "timeout_clamped",
  "cancelled",
]);

const TRACE_LEVELS = new Set<TraceLevel>(["info", "warn", "error"]);

const REJECTION_CODES = new Set<RejectionCode>([
  "queue_full",
  "rate_limited",
  "client_already_queued",
  "job_not_cancellable",
  "invalid_request",
  "server_busy",
  "wal_not_found",
  "raft_no_leader",
  "raft_log_full",
]);

const ERROR_CODES = new Set<ErrorCode>([
  "frame_too_large",
  "unsupported_version",
  "malformed_json",
  "out_of_bounds",
  "slow_consumer",
  "internal_encoding_error",
]);

function ok<T>(value: T): Result<T, CodecError> {
  return { ok: true, value };
}

function err<T = never>(code: CodecErrorCode, detail: string): Result<T, CodecError> {
  return { ok: false, error: { code, detail } };
}

function utf8ByteLen(s: string): number {
  return textEncoder.encode(s).byteLength;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

const MAX_U32 = 0xffff_ffff;

function isU32(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_U32;
}

function isNonNegSafeInt(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_SAFE_JS_INT;
}

function isSignedSafeInt(v: unknown): v is number {
  return (
    typeof v === "number" &&
    Number.isSafeInteger(v) &&
    v >= -MAX_SAFE_JS_INT &&
    v <= MAX_SAFE_JS_INT
  );
}

function isNullableNonNegSafeInt(v: unknown): v is number | null {
  return v === null || isNonNegSafeInt(v);
}

function isLoadMode(v: unknown): v is LoadBenchmarkMode {
  return typeof v === "string" && LOAD_MODES.has(v as LoadBenchmarkMode);
}

function isSympathyMode(v: unknown): v is SympathyExperimentMode {
  return typeof v === "string" && SYMPATHY_MODES.has(v as SympathyExperimentMode);
}

function isSympathyPhase(v: unknown): v is SympathyPhase {
  return typeof v === "string" && SYMPATHY_PHASES.has(v as SympathyPhase);
}

export function validateSympathyJobRequest(
  req: SympathyJobRequest,
): Result<SympathyJobRequest, CodecError> {
  if (req.mode === "false_sharing") {
    if (
      !Number.isInteger(req.threads) ||
      req.threads < SYMPATHY_MIN_THREADS ||
      req.threads > SYMPATHY_MAX_THREADS
    ) {
      return err(
        "out_of_bounds",
        `threads must be ${SYMPATHY_MIN_THREADS}..=${SYMPATHY_MAX_THREADS}`,
      );
    }
    if (
      !Number.isSafeInteger(req.iterations_per_thread) ||
      req.iterations_per_thread < SYMPATHY_MIN_ITERS_PER_THREAD ||
      req.iterations_per_thread > SYMPATHY_MAX_ITERS_PER_THREAD
    ) {
      return err(
        "out_of_bounds",
        `iterations_per_thread must be ${SYMPATHY_MIN_ITERS_PER_THREAD}..=${SYMPATHY_MAX_ITERS_PER_THREAD}`,
      );
    }
    return ok({
      mode: "false_sharing",
      threads: req.threads,
      iterations_per_thread: req.iterations_per_thread,
    });
  }
  if (req.mode === "aos_vs_soa") {
    if (
      !Number.isInteger(req.entity_count) ||
      req.entity_count < SYMPATHY_MIN_ENTITIES ||
      req.entity_count > SYMPATHY_MAX_ENTITIES
    ) {
      return err(
        "out_of_bounds",
        `entity_count must be ${SYMPATHY_MIN_ENTITIES}..=${SYMPATHY_MAX_ENTITIES}`,
      );
    }
    if (
      !Number.isInteger(req.passes) ||
      req.passes < SYMPATHY_MIN_PASSES ||
      req.passes > SYMPATHY_MAX_PASSES
    ) {
      return err("out_of_bounds", `passes must be ${SYMPATHY_MIN_PASSES}..=${SYMPATHY_MAX_PASSES}`);
    }
    return ok({
      mode: "aos_vs_soa",
      entity_count: req.entity_count,
      passes: req.passes,
    });
  }
  return err("invalid_schema", "unsupported sympathy experiment mode");
}

export function validateLoadJobRequest(req: LoadJobRequest): Result<LoadJobRequest, CodecError> {
  if (!isLoadMode(req.mode)) {
    return err("invalid_schema", "unsupported benchmark mode");
  }
  if (
    !Number.isInteger(req.concurrency) ||
    req.concurrency < MIN_LOAD_CONCURRENCY ||
    req.concurrency > MAX_LOAD_CONCURRENCY
  ) {
    return err(
      "out_of_bounds",
      `concurrency must be ${MIN_LOAD_CONCURRENCY}..=${MAX_LOAD_CONCURRENCY}`,
    );
  }
  if (
    !Number.isInteger(req.duration_ms) ||
    req.duration_ms < MIN_LOAD_DURATION_MS ||
    req.duration_ms > MAX_LOAD_DURATION_MS
  ) {
    return err(
      "out_of_bounds",
      `duration_ms must be ${MIN_LOAD_DURATION_MS}..=${MAX_LOAD_DURATION_MS}`,
    );
  }
  if (
    !Number.isInteger(req.payload_bytes) ||
    req.payload_bytes < MIN_LOAD_PAYLOAD_BYTES ||
    req.payload_bytes > MAX_LOAD_PAYLOAD_BYTES
  ) {
    return err(
      "out_of_bounds",
      `payload_bytes must be ${MIN_LOAD_PAYLOAD_BYTES}..=${MAX_LOAD_PAYLOAD_BYTES}`,
    );
  }
  return ok({
    mode: req.mode,
    concurrency: req.concurrency,
    duration_ms: req.duration_ms,
    payload_bytes: req.payload_bytes,
  });
}

/**
 * Validates and encodes a Browser -> Control Plane command into a bounded JSON frame.
 */
export function encodeClientCommand(msg: ClientMessage): Result<string, CodecError> {
  let validatedMsg: ClientMessage;
  switch (msg.type) {
    case "submit_load_job": {
      const checked = validateLoadJobRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "submit_load_job", payload: checked.value };
      break;
    }
    case "submit_sympathy_job": {
      const checked = validateSympathyJobRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "submit_sympathy_job", payload: checked.value };
      break;
    }
    case "cancel_queued_job": {
      if (!isNonNegSafeInt(msg.payload.job_id)) {
        return err("out_of_bounds", "job_id must be a non-negative safe integer");
      }
      validatedMsg = { type: "cancel_queued_job", payload: { job_id: msg.payload.job_id } };
      break;
    }
    case "ping": {
      if (!isNonNegSafeInt(msg.payload.client_ts_ms)) {
        return err("out_of_bounds", "client_ts_ms must be a non-negative safe integer");
      }
      validatedMsg = { type: "ping", payload: { client_ts_ms: msg.payload.client_ts_ms } };
      break;
    }
    case "wal_append": {
      const checked = validateWalAppendRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "wal_append", payload: checked.value };
      break;
    }
    case "wal_lookup": {
      const checked = validateWalLookupRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "wal_lookup", payload: checked.value };
      break;
    }
    case "wal_inspect_frame": {
      const checked = validateWalInspectFrameRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "wal_inspect_frame", payload: checked.value };
      break;
    }
    case "wal_simulate_fault": {
      const checked = validateWalFaultSimRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "wal_simulate_fault", payload: checked.value };
      break;
    }
    case "raft_action": {
      const checked = validateRaftChaosAction(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "raft_action", payload: checked.value };
      break;
    }
    case "raft_reset": {
      const checked = validateRaftResetRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "raft_reset", payload: checked.value };
      break;
    }
    case "raft_replay": {
      const checked = validateRaftReplayRequest(msg.payload);
      if (!checked.ok) {
        return checked;
      }
      validatedMsg = { type: "raft_replay", payload: checked.value };
      break;
    }
    default:
      return err("invalid_schema", "unknown client message type");
  }

  const envelope: ClientEnvelope = { v: PROTOCOL_VERSION, msg: validatedMsg };
  const json = JSON.stringify(envelope);
  if (utf8ByteLen(json) > MAX_CLIENT_FRAME_BYTES) {
    return err("frame_too_large", `client frame exceeds ${MAX_CLIENT_FRAME_BYTES} B cap`);
  }
  return ok(json);
}

function parseLatencyPercentiles(raw: unknown): Result<LatencyPercentilesUs, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "latency must be an object");
  }
  const { p50_us, p95_us, p99_us, p999_us, max_us } = raw;
  if (
    !isNonNegSafeInt(p50_us) ||
    !isNonNegSafeInt(p95_us) ||
    !isNonNegSafeInt(p99_us) ||
    !isNonNegSafeInt(p999_us) ||
    !isNonNegSafeInt(max_us)
  ) {
    return err("invalid_schema", "latency percentile fields must be non-negative safe integers");
  }
  if (!(p50_us <= p95_us && p95_us <= p99_us && p99_us <= p999_us && p999_us <= max_us)) {
    return err("invalid_latency_order", "latency percentiles violate monotonic ordering");
  }
  return ok({ p50_us, p95_us, p99_us, p999_us, max_us });
}

function parseTelemetrySnapshot(raw: unknown): Result<TelemetrySnapshot, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "telemetry_tick payload must be an object");
  }
  const {
    heap_in_use_bytes,
    rss_bytes,
    alloc_ops_per_sec,
    dealloc_ops_per_sec,
    active_workload_tasks,
    connected_peers,
    uptime_ms,
  } = raw;
  if (
    !isNonNegSafeInt(heap_in_use_bytes) ||
    !isNullableNonNegSafeInt(rss_bytes) ||
    !isNonNegSafeInt(alloc_ops_per_sec) ||
    !isNonNegSafeInt(dealloc_ops_per_sec) ||
    !isNonNegSafeInt(active_workload_tasks) ||
    !isNonNegSafeInt(connected_peers) ||
    !isNonNegSafeInt(uptime_ms)
  ) {
    return err("invalid_schema", "invalid telemetry_tick field types");
  }
  if (!isU32(active_workload_tasks) || !isU32(connected_peers)) {
    return err("out_of_bounds", "telemetry_tick u32 counter exceeds u32::MAX");
  }
  return ok({
    heap_in_use_bytes,
    rss_bytes,
    alloc_ops_per_sec,
    dealloc_ops_per_sec,
    active_workload_tasks,
    connected_peers,
    uptime_ms,
  });
}

function parseQueueStatus(raw: unknown): Result<QueueStatusSnapshot, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "queue_status payload must be an object");
  }
  const {
    active_job_id,
    active_mode,
    active_sympathy_mode: rawSympathyMode,
    queued_count,
    max_queue_depth,
    spectator_count,
    your_job_id,
    your_position,
  } = raw;
  const active_sympathy_mode = rawSympathyMode === undefined ? null : rawSympathyMode;
  if (
    !isNullableNonNegSafeInt(active_job_id) ||
    !(active_mode === null || isLoadMode(active_mode)) ||
    !(active_sympathy_mode === null || isSympathyMode(active_sympathy_mode)) ||
    !isNonNegSafeInt(queued_count) ||
    !isNonNegSafeInt(max_queue_depth) ||
    !isNonNegSafeInt(spectator_count) ||
    !isNullableNonNegSafeInt(your_job_id) ||
    !isNullableNonNegSafeInt(your_position)
  ) {
    return err("invalid_schema", "invalid queue_status field types");
  }
  if (max_queue_depth > MAX_QUEUE_DEPTH || queued_count > max_queue_depth || !isU32(spectator_count)) {
    return err("out_of_bounds", "queue_status counter out of bounds");
  }
  if (active_mode !== null && active_sympathy_mode !== null) {
    return err("invalid_schema", "active_mode and active_sympathy_mode are mutually exclusive");
  }
  const hasActiveMode = active_mode !== null || active_sympathy_mode !== null;
  if ((active_job_id !== null) !== hasActiveMode) {
    return err("invalid_schema", "active_job_id and active mode presence mismatch");
  }
  if ((your_job_id !== null) !== (your_position !== null)) {
    return err("invalid_schema", "your_job_id and your_position presence mismatch");
  }
  if (your_position === 0 && active_job_id === null) {
    return err("invalid_schema", "your_position == 0 requires active_job_id");
  }
  if (your_position !== null && your_position > queued_count) {
    return err("out_of_bounds", "your_position exceeds queued_count");
  }
  return ok({
    active_job_id,
    active_mode,
    active_sympathy_mode,
    queued_count,
    max_queue_depth,
    spectator_count,
    your_job_id,
    your_position,
  });
}

function parseLoadProgress(raw: unknown): Result<LoadProgressTick, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "load_progress payload must be an object");
  }
  const { job_id, mode, elapsed_ms, total_ops, ops_per_sec, latency } = raw;
  if (
    !isNonNegSafeInt(job_id) ||
    !isLoadMode(mode) ||
    !isNonNegSafeInt(elapsed_ms) ||
    !isNonNegSafeInt(total_ops) ||
    !isNonNegSafeInt(ops_per_sec)
  ) {
    return err("invalid_schema", "invalid load_progress field types");
  }
  if (elapsed_ms > MAX_LOAD_DURATION_MS) {
    return err("out_of_bounds", `load_progress elapsed_ms exceeds ${MAX_LOAD_DURATION_MS}`);
  }
  const lat = parseLatencyPercentiles(latency);
  if (!lat.ok) {
    return lat;
  }
  return ok({
    job_id,
    mode,
    elapsed_ms,
    total_ops,
    ops_per_sec,
    latency: lat.value,
  });
}

function parseLoadSummary(raw: unknown): Result<LoadRunSummary, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "load_completed payload must be an object");
  }
  const {
    job_id,
    mode,
    elapsed_ms,
    terminated_reason,
    total_ops,
    ops_per_sec,
    latency,
    alloc_bytes_delta,
    alloc_count_delta,
  } = raw;
  if (
    !isNonNegSafeInt(job_id) ||
    !isLoadMode(mode) ||
    !isNonNegSafeInt(elapsed_ms) ||
    typeof terminated_reason !== "string" ||
    !TERMINATION_REASONS.has(terminated_reason as RunTerminationReason) ||
    !isNonNegSafeInt(total_ops) ||
    !isNonNegSafeInt(ops_per_sec) ||
    !isSignedSafeInt(alloc_bytes_delta) ||
    !isNonNegSafeInt(alloc_count_delta)
  ) {
    return err("invalid_schema", "invalid load_completed field types");
  }
  if (elapsed_ms > MAX_LOAD_DURATION_MS) {
    return err("out_of_bounds", `load_completed elapsed_ms exceeds ${MAX_LOAD_DURATION_MS}`);
  }
  const lat = parseLatencyPercentiles(latency);
  if (!lat.ok) {
    return lat;
  }
  return ok({
    job_id,
    mode,
    elapsed_ms,
    terminated_reason: terminated_reason as RunTerminationReason,
    total_ops,
    ops_per_sec,
    latency: lat.value,
    alloc_bytes_delta,
    alloc_count_delta,
  });
}

function parseSympathyHalfMetrics(raw: unknown): Result<SympathyHalfMetrics, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "sympathy half metrics must be an object");
  }
  const {
    elapsed_us,
    total_ops,
    ops_per_sec,
    ns_per_op_x100,
    bytes_processed,
    cache_line_util_pct,
    checksum,
    terminated_reason,
  } = raw;
  if (
    !isNonNegSafeInt(elapsed_us) ||
    !isNonNegSafeInt(total_ops) ||
    !isNonNegSafeInt(ops_per_sec) ||
    !isNonNegSafeInt(ns_per_op_x100) ||
    !isNonNegSafeInt(bytes_processed) ||
    !isNonNegSafeInt(cache_line_util_pct) ||
    !isNonNegSafeInt(checksum) ||
    typeof terminated_reason !== "string" ||
    !TERMINATION_REASONS.has(terminated_reason as RunTerminationReason)
  ) {
    return err("invalid_schema", "invalid sympathy half metrics field types");
  }
  if (cache_line_util_pct < 1 || cache_line_util_pct > 100) {
    return err("out_of_bounds", "cache_line_util_pct must be 1..=100");
  }
  return ok({
    elapsed_us,
    total_ops,
    ops_per_sec,
    ns_per_op_x100,
    bytes_processed,
    cache_line_util_pct,
    checksum,
    terminated_reason: terminated_reason as RunTerminationReason,
  });
}

function parseSympathyProgress(raw: unknown): Result<SympathyProgressTick, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "sympathy_progress payload must be an object");
  }
  const { job_id, mode, phase, elapsed_ms, progress_pct, ops_completed } = raw;
  if (
    !isNonNegSafeInt(job_id) ||
    !isSympathyMode(mode) ||
    !isSympathyPhase(phase) ||
    !isNonNegSafeInt(elapsed_ms) ||
    !isNonNegSafeInt(progress_pct) ||
    !isNonNegSafeInt(ops_completed)
  ) {
    return err("invalid_schema", "invalid sympathy_progress field types");
  }
  if (elapsed_ms > MAX_LOAD_DURATION_MS) {
    return err("out_of_bounds", `sympathy_progress elapsed_ms exceeds ${MAX_LOAD_DURATION_MS}`);
  }
  if (progress_pct > 100) {
    return err("out_of_bounds", "sympathy_progress progress_pct exceeds 100");
  }
  return ok({
    job_id,
    mode,
    phase,
    elapsed_ms,
    progress_pct,
    ops_completed,
  });
}

function parseSympathySummary(raw: unknown): Result<SympathyRunSummary, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "sympathy_completed payload must be an object");
  }
  const {
    job_id,
    mode,
    effective_threads,
    host_available_parallelism,
    elapsed_ms,
    terminated_reason,
    baseline,
    optimized,
    speedup_x100,
    alloc_bytes_delta,
    alloc_count_delta,
  } = raw;
  if (
    !isNonNegSafeInt(job_id) ||
    !isSympathyMode(mode) ||
    !isNonNegSafeInt(effective_threads) ||
    !isNonNegSafeInt(host_available_parallelism) ||
    !isNonNegSafeInt(elapsed_ms) ||
    typeof terminated_reason !== "string" ||
    !TERMINATION_REASONS.has(terminated_reason as RunTerminationReason) ||
    !isNonNegSafeInt(speedup_x100) ||
    !isSignedSafeInt(alloc_bytes_delta) ||
    !isNonNegSafeInt(alloc_count_delta)
  ) {
    return err("invalid_schema", "invalid sympathy_completed field types");
  }
  if (effective_threads < 1 || effective_threads > SYMPATHY_MAX_THREADS) {
    return err("out_of_bounds", `effective_threads must be 1..=${SYMPATHY_MAX_THREADS}`);
  }
  if (host_available_parallelism < 1) {
    return err("out_of_bounds", "host_available_parallelism must be >= 1");
  }
  if (elapsed_ms > MAX_LOAD_DURATION_MS) {
    return err("out_of_bounds", `sympathy_completed elapsed_ms exceeds ${MAX_LOAD_DURATION_MS}`);
  }
  if (speedup_x100 > SYMPATHY_MAX_SPEEDUP_X100) {
    return err("out_of_bounds", `speedup_x100 exceeds ${SYMPATHY_MAX_SPEEDUP_X100}`);
  }
  const baseParsed = parseSympathyHalfMetrics(baseline);
  if (!baseParsed.ok) {
    return baseParsed;
  }
  const optParsed = parseSympathyHalfMetrics(optimized);
  if (!optParsed.ok) {
    return optParsed;
  }
  return ok({
    job_id,
    mode,
    effective_threads,
    host_available_parallelism,
    elapsed_ms,
    terminated_reason: terminated_reason as RunTerminationReason,
    baseline: baseParsed.value,
    optimized: optParsed.value,
    speedup_x100,
    alloc_bytes_delta,
    alloc_count_delta,
  });
}

function parseTraceEvent(raw: unknown): Result<TraceLogEvent, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "trace_event payload must be an object");
  }
  const { ts_us, level, target, message } = raw;
  if (
    !isNonNegSafeInt(ts_us) ||
    typeof level !== "string" ||
    !TRACE_LEVELS.has(level as TraceLevel) ||
    typeof target !== "string" ||
    typeof message !== "string"
  ) {
    return err("invalid_schema", "invalid trace_event field types");
  }
  if (utf8ByteLen(target) > MAX_TRACE_TARGET_BYTES) {
    return err("out_of_bounds", "trace target exceeds byte cap");
  }
  if (utf8ByteLen(message) > MAX_TRACE_MESSAGE_BYTES) {
    return err("out_of_bounds", "trace message exceeds byte cap");
  }
  return ok({
    ts_us,
    level: level as TraceLevel,
    target,
    message,
  });
}

function parseProtocolErrorFrame(raw: unknown): Result<ProtocolErrorFrame, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "server_error payload must be an object");
  }
  const { code, detail } = raw;
  if (
    typeof code !== "string" ||
    !ERROR_CODES.has(code as ErrorCode) ||
    typeof detail !== "string"
  ) {
    return err("invalid_schema", "invalid server_error field types");
  }
  if (utf8ByteLen(detail) > MAX_ERROR_DETAIL_BYTES) {
    return err("out_of_bounds", "server_error detail exceeds byte cap");
  }
  return ok({ code: code as ErrorCode, detail });
}

function parseServerMessage(raw: unknown): Result<ServerMessage, CodecError> {
  if (!isRecord(raw) || typeof raw.type !== "string" || !("payload" in raw)) {
    return err("invalid_schema", "server msg requires type and payload");
  }
  const { type, payload } = raw;
  switch (type) {
    case "pong": {
      if (
        !isRecord(payload) ||
        !isNonNegSafeInt(payload.client_ts_ms) ||
        !isNonNegSafeInt(payload.server_ts_ms)
      ) {
        return err("invalid_schema", "invalid pong payload");
      }
      return ok({
        type: "pong",
        payload: {
          client_ts_ms: payload.client_ts_ms,
          server_ts_ms: payload.server_ts_ms,
        },
      });
    }
    case "telemetry_tick": {
      const parsed = parseTelemetrySnapshot(payload);
      return parsed.ok ? ok({ type: "telemetry_tick", payload: parsed.value }) : parsed;
    }
    case "queue_status": {
      const parsed = parseQueueStatus(payload);
      return parsed.ok ? ok({ type: "queue_status", payload: parsed.value }) : parsed;
    }
    case "job_accepted": {
      if (
        !isRecord(payload) ||
        !isNonNegSafeInt(payload.job_id) ||
        !isNonNegSafeInt(payload.queue_position)
      ) {
        return err("invalid_schema", "invalid job_accepted payload");
      }
      if (payload.queue_position > MAX_QUEUE_DEPTH) {
        return err("out_of_bounds", "job_accepted queue_position exceeds MAX_QUEUE_DEPTH");
      }
      return ok({
        type: "job_accepted",
        payload: { job_id: payload.job_id, queue_position: payload.queue_position },
      });
    }
    case "job_cancelled": {
      if (!isRecord(payload) || !isNonNegSafeInt(payload.job_id)) {
        return err("invalid_schema", "invalid job_cancelled payload");
      }
      return ok({ type: "job_cancelled", payload: { job_id: payload.job_id } });
    }
    case "job_rejected": {
      if (
        !isRecord(payload) ||
        typeof payload.code !== "string" ||
        !REJECTION_CODES.has(payload.code as RejectionCode) ||
        !isNullableNonNegSafeInt(payload.retry_after_ms)
      ) {
        return err("invalid_schema", "invalid job_rejected payload");
      }
      if (payload.retry_after_ms !== null && !isU32(payload.retry_after_ms)) {
        return err("out_of_bounds", "job_rejected retry_after_ms exceeds u32::MAX");
      }
      return ok({
        type: "job_rejected",
        payload: {
          code: payload.code as RejectionCode,
          retry_after_ms: payload.retry_after_ms,
        },
      });
    }
    case "load_progress": {
      const parsed = parseLoadProgress(payload);
      return parsed.ok ? ok({ type: "load_progress", payload: parsed.value }) : parsed;
    }
    case "load_completed": {
      const parsed = parseLoadSummary(payload);
      return parsed.ok ? ok({ type: "load_completed", payload: parsed.value }) : parsed;
    }
    case "sympathy_progress": {
      const parsed = parseSympathyProgress(payload);
      return parsed.ok ? ok({ type: "sympathy_progress", payload: parsed.value }) : parsed;
    }
    case "sympathy_completed": {
      const parsed = parseSympathySummary(payload);
      return parsed.ok ? ok({ type: "sympathy_completed", payload: parsed.value }) : parsed;
    }
    case "wal_snapshot": {
      const parsed = parseWalStateSnapshot(payload);
      return parsed.ok ? ok({ type: "wal_snapshot", payload: parsed.value }) : parsed;
    }
    case "wal_append_result": {
      const parsed = parseWalAppendOutcome(payload);
      return parsed.ok ? ok({ type: "wal_append_result", payload: parsed.value }) : parsed;
    }
    case "wal_lookup_result": {
      const parsed = parseWalLookupOutcome(payload);
      return parsed.ok ? ok({ type: "wal_lookup_result", payload: parsed.value }) : parsed;
    }
    case "wal_frame_inspection": {
      const parsed = parseWalFrameDetail(payload);
      return parsed.ok ? ok({ type: "wal_frame_inspection", payload: parsed.value }) : parsed;
    }
    case "wal_fault_result": {
      const parsed = parseWalFaultSimulation(payload);
      return parsed.ok ? ok({ type: "wal_fault_result", payload: parsed.value }) : parsed;
    }
    case "raft_snapshot": {
      const parsed = parseRaftStateSnapshot(payload);
      return parsed.ok ? ok({ type: "raft_snapshot", payload: parsed.value }) : parsed;
    }
    case "raft_action_result": {
      const parsed = parseRaftActionAck(payload);
      return parsed.ok ? ok({ type: "raft_action_result", payload: parsed.value }) : parsed;
    }
    case "raft_replay_result": {
      const parsed = parseRaftReplayOutcome(payload);
      return parsed.ok ? ok({ type: "raft_replay_result", payload: parsed.value }) : parsed;
    }
    case "trace_event": {
      const parsed = parseTraceEvent(payload);
      return parsed.ok ? ok({ type: "trace_event", payload: parsed.value }) : parsed;
    }
    case "server_error": {
      const parsed = parseProtocolErrorFrame(payload);
      return parsed.ok ? ok({ type: "server_error", payload: parsed.value }) : parsed;
    }
    default:
      return err("invalid_schema", `unknown server message type: ${type}`);
  }
}

/**
 * Fail-closed decoder for Control Plane -> Browser WebSocket text frames.
 *
 * Enforces `MAX_SERVER_FRAME_BYTES` before JSON parsing, checks `v === PROTOCOL_VERSION`,
 * and validates every variant's schema and monotonic latency ordering.
 */
export function decodeServerEnvelope(raw: string): Result<ServerEnvelope, CodecError> {
  // Fast UTF-16 length guard before UTF-8 byte counting (a 1-byte/char string > cap is already too large).
  if (raw.length > MAX_SERVER_FRAME_BYTES || utf8ByteLen(raw) > MAX_SERVER_FRAME_BYTES) {
    return err("frame_too_large", `server frame exceeds ${MAX_SERVER_FRAME_BYTES} B cap`);
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return err("malformed_json", "invalid JSON syntax");
  }

  if (!isRecord(parsed)) {
    return err("invalid_schema", "server envelope must be a JSON object");
  }

  if (parsed.v !== PROTOCOL_VERSION) {
    return err(
      "unsupported_version",
      `unsupported protocol version (expected ${PROTOCOL_VERSION})`,
    );
  }

  if (!isNonNegSafeInt(parsed.seq) || !isNonNegSafeInt(parsed.ts_ms)) {
    return err("invalid_schema", "seq and ts_ms must be non-negative safe integers");
  }

  const msg = parseServerMessage(parsed.msg);
  if (!msg.ok) {
    return msg;
  }

  return ok({
    v: PROTOCOL_VERSION,
    seq: parsed.seq,
    ts_ms: parsed.ts_ms,
    msg: msg.value,
  });
}
