import type { RaftActionAck } from "../generated/protocol/RaftActionAck";
import type { RaftChaosAction } from "../generated/protocol/RaftChaosAction";
import type { RaftEventKind } from "../generated/protocol/RaftEventKind";
import type { RaftEventRecord } from "../generated/protocol/RaftEventRecord";
import type { RaftLogEntry } from "../generated/protocol/RaftLogEntry";
import type { RaftNodeView } from "../generated/protocol/RaftNodeView";
import type { RaftPacketView } from "../generated/protocol/RaftPacketView";
import type { RaftReplayOutcome } from "../generated/protocol/RaftReplayOutcome";
import type { RaftReplayRequest } from "../generated/protocol/RaftReplayRequest";
import type { RaftResetRequest } from "../generated/protocol/RaftResetRequest";
import type { RaftRole } from "../generated/protocol/RaftRole";
import type { RaftRpcKind } from "../generated/protocol/RaftRpcKind";
import type { RaftScenarioPreset } from "../generated/protocol/RaftScenarioPreset";
import type { RaftScheduledFault } from "../generated/protocol/RaftScheduledFault";
import type { RaftStateSnapshot } from "../generated/protocol/RaftStateSnapshot";
import type { CodecError, CodecErrorCode, Result } from "./codec";
import {
  MAX_SAFE_JS_INT,
  RAFT_DIGEST_HEX_LEN,
  RAFT_MAX_ACTION_LABEL_BYTES,
  RAFT_MAX_COMMAND_BYTES,
  RAFT_MAX_DELAY_MS,
  RAFT_MAX_DROP_RATE_PCT,
  RAFT_MAX_EVENT_SUMMARY_BYTES,
  RAFT_MAX_INFLIGHT_PACKETS,
  RAFT_MAX_LOG_ENTRIES,
  RAFT_MAX_REPLAY_ACTIONS,
  RAFT_MAX_REPLAY_EVENTS,
  RAFT_MAX_REPLAY_HORIZON_MS,
  RAFT_MIN_COMMAND_BYTES,
  RAFT_MIN_REPLAY_HORIZON_MS,
  RAFT_NODE_COUNT,
  RAFT_RECENT_EVENTS_CAP,
  RAFT_SNAPSHOT_PACKETS_CAP,
} from "./constants";

const ROLES = new Set<RaftRole>(["follower", "candidate", "leader"]);
const RPC_KINDS = new Set<RaftRpcKind>([
  "request_vote",
  "request_vote_reply",
  "append_entries",
  "append_entries_reply",
]);
const EVENT_KINDS = new Set<RaftEventKind>([
  "election_started",
  "leader_elected",
  "client_proposed",
  "entry_committed",
  "log_rolled_back",
  "node_killed",
  "node_restarted",
  "partitioned",
  "healed",
  "fault_config_changed",
  "packet_dropped",
  "cluster_reset",
]);
const PRESETS = new Set<RaftScenarioPreset>([
  "leader_failover",
  "split_brain_rollback",
  "flaky_network",
  "custom_schedule",
]);

const HEX_16_LOWER_RE = /^[0-9a-f]{16}$/;
const MAX_U32 = 0xffff_ffff;
const utf8Encoder = new TextEncoder();

function utf8ByteLen(s: string): number {
  return utf8Encoder.encode(s).byteLength;
}

function ok<T>(value: T): Result<T, CodecError> {
  return { ok: true, value };
}

function err<T = never>(code: CodecErrorCode, detail: string): Result<T, CodecError> {
  return { ok: false, error: { code, detail } };
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function isNonNegSafeInt(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_SAFE_JS_INT;
}

function isU32(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_U32;
}

function isNodeId(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 1 && v <= RAFT_NODE_COUNT;
}

function isPrintableAscii(s: string): boolean {
  for (let i = 0; i < s.length; i += 1) {
    const c = s.charCodeAt(i);
    if (c < 0x20 || c > 0x7e) {
      return false;
    }
  }
  return true;
}

function validateCommand(raw: unknown): Result<string, CodecError> {
  if (typeof raw !== "string") {
    return err("invalid_schema", "command must be a string");
  }
  if (!isPrintableAscii(raw)) {
    return err("out_of_bounds", "command must be printable ASCII (0x20..=0x7E)");
  }
  const trimmed = raw.replace(/^ +| +$/g, "");
  if (trimmed.length < RAFT_MIN_COMMAND_BYTES || trimmed.length > RAFT_MAX_COMMAND_BYTES) {
    return err(
      "out_of_bounds",
      `command must be ${RAFT_MIN_COMMAND_BYTES}..=${RAFT_MAX_COMMAND_BYTES} printable ASCII characters`,
    );
  }
  return ok(trimmed);
}

export function validateRaftChaosAction(
  raw: RaftChaosAction | unknown,
): Result<RaftChaosAction, CodecError> {
  if (!isRecord(raw) || typeof raw.action !== "string") {
    return err("invalid_schema", "raft action must be a tagged object");
  }
  switch (raw.action) {
    case "kill_leader":
      return ok({ action: "kill_leader" });
    case "restart_all":
      return ok({ action: "restart_all" });
    case "partition3v2":
      return ok({ action: "partition3v2" });
    case "heal_network":
      return ok({ action: "heal_network" });
    case "kill_node":
      if (!isNodeId(raw.node_id)) {
        return err("out_of_bounds", "node_id must be 1..=5");
      }
      return ok({ action: "kill_node", node_id: raw.node_id });
    case "restart_node":
      if (!isNodeId(raw.node_id)) {
        return err("out_of_bounds", "node_id must be 1..=5");
      }
      return ok({ action: "restart_node", node_id: raw.node_id });
    case "set_network_faults":
      if (!isU32(raw.delay_ms) || raw.delay_ms > RAFT_MAX_DELAY_MS) {
        return err("out_of_bounds", `delay_ms must be 0..=${RAFT_MAX_DELAY_MS}`);
      }
      if (
        typeof raw.drop_rate_pct !== "number" ||
        !Number.isSafeInteger(raw.drop_rate_pct) ||
        raw.drop_rate_pct < 0 ||
        raw.drop_rate_pct > RAFT_MAX_DROP_RATE_PCT
      ) {
        return err("out_of_bounds", `drop_rate_pct must be 0..=${RAFT_MAX_DROP_RATE_PCT}`);
      }
      return ok({
        action: "set_network_faults",
        delay_ms: raw.delay_ms,
        drop_rate_pct: raw.drop_rate_pct,
      });
    case "propose": {
      const cmd = validateCommand(raw.command);
      if (!cmd.ok) {
        return cmd;
      }
      const target = raw.target_node ?? null;
      if (target !== null && !isNodeId(target)) {
        return err("out_of_bounds", "target_node must be null or 1..=5");
      }
      return ok({ action: "propose", command: cmd.value, target_node: target });
    }
    default:
      return err("invalid_schema", `unknown raft action: ${raw.action}`);
  }
}

export function validateRaftResetRequest(
  req: RaftResetRequest,
): Result<RaftResetRequest, CodecError> {
  if (!isNonNegSafeInt(req.seed)) {
    return err("out_of_bounds", "seed must be a non-negative safe integer");
  }
  return ok({ seed: req.seed });
}

export function validateRaftReplayRequest(
  req: RaftReplayRequest,
): Result<RaftReplayRequest, CodecError> {
  if (!isNonNegSafeInt(req.seed)) {
    return err("out_of_bounds", "seed must be a non-negative safe integer");
  }
  if (typeof req.preset !== "string" || !PRESETS.has(req.preset as RaftScenarioPreset)) {
    return err("invalid_schema", "unsupported Raft replay preset");
  }
  if (
    !isU32(req.horizon_ms) ||
    req.horizon_ms < RAFT_MIN_REPLAY_HORIZON_MS ||
    req.horizon_ms > RAFT_MAX_REPLAY_HORIZON_MS
  ) {
    return err(
      "out_of_bounds",
      `horizon_ms must be ${RAFT_MIN_REPLAY_HORIZON_MS}..=${RAFT_MAX_REPLAY_HORIZON_MS}`,
    );
  }
  if (!Array.isArray(req.schedule) || req.schedule.length > RAFT_MAX_REPLAY_ACTIONS) {
    return err("out_of_bounds", `schedule must contain at most ${RAFT_MAX_REPLAY_ACTIONS} actions`);
  }
  if (req.preset !== "custom_schedule" && req.schedule.length > 0) {
    return err("out_of_bounds", "built-in presets require an empty custom schedule");
  }

  const schedule: RaftScheduledFault[] = [];
  for (const item of req.schedule) {
    if (!isRecord(item) || !isU32(item.at_ms) || item.at_ms > req.horizon_ms) {
      return err("out_of_bounds", "scheduled fault at_ms must be <= horizon_ms");
    }
    const act = validateRaftChaosAction(item.action);
    if (!act.ok) {
      return act;
    }
    schedule.push({ at_ms: item.at_ms, action: act.value });
  }

  return ok({
    seed: req.seed,
    preset: req.preset as RaftScenarioPreset,
    horizon_ms: req.horizon_ms,
    schedule,
  });
}

function parseLogEntry(raw: unknown): Result<RaftLogEntry, CodecError> {
  if (!isRecord(raw) || !isU32(raw.index) || raw.index < 1 || !isU32(raw.term)) {
    return err("invalid_schema", "invalid raft log entry");
  }
  const cmd = validateCommand(raw.command);
  if (!cmd.ok) {
    return cmd;
  }
  return ok({ index: raw.index, term: raw.term, command: cmd.value });
}

function parseNodeView(raw: unknown): Result<RaftNodeView, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft node view must be an object");
  }
  if (
    !isNodeId(raw.node_id) ||
    typeof raw.role !== "string" ||
    !ROLES.has(raw.role as RaftRole) ||
    !isU32(raw.term) ||
    (raw.voted_for !== null && !isNodeId(raw.voted_for)) ||
    (raw.leader_id !== null && !isNodeId(raw.leader_id)) ||
    typeof raw.alive !== "boolean" ||
    (raw.partition_group !== 0 && raw.partition_group !== 1) ||
    !isU32(raw.election_elapsed_ms) ||
    !isU32(raw.election_timeout_ms) ||
    !isU32(raw.commit_index) ||
    !isU32(raw.last_log_index) ||
    !isU32(raw.last_log_term) ||
    !Array.isArray(raw.log) ||
    raw.log.length > RAFT_MAX_LOG_ENTRIES
  ) {
    return err("invalid_schema", "invalid raft node fields");
  }
  const log: RaftLogEntry[] = [];
  for (let idx = 0; idx < raw.log.length; idx += 1) {
    const parsed = parseLogEntry(raw.log[idx]);
    if (!parsed.ok) {
      return parsed;
    }
    if (parsed.value.index !== idx + 1) {
      return err("out_of_bounds", `entry.index must be sequential (${idx + 1})`);
    }
    log.push(parsed.value);
  }
  if (raw.commit_index > log.length) {
    return err("out_of_bounds", "commit_index exceeds log length");
  }
  if (raw.last_log_index !== log.length) {
    return err("out_of_bounds", "last_log_index must equal log length");
  }
  const expectedLastTerm = log.length > 0 ? (log[log.length - 1]?.term ?? 0) : 0;
  if (raw.last_log_term !== expectedLastTerm) {
    return err("out_of_bounds", "last_log_term must match final log entry term");
  }
  return ok({
    node_id: raw.node_id,
    role: raw.role as RaftRole,
    term: raw.term,
    voted_for: raw.voted_for as number | null,
    leader_id: raw.leader_id as number | null,
    alive: raw.alive,
    partition_group: raw.partition_group,
    election_elapsed_ms: raw.election_elapsed_ms,
    election_timeout_ms: raw.election_timeout_ms,
    commit_index: raw.commit_index,
    last_log_index: raw.last_log_index,
    last_log_term: raw.last_log_term,
    log,
  });
}

function parsePacketView(raw: unknown): Result<RaftPacketView, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft packet must be an object");
  }
  if (
    !isNonNegSafeInt(raw.packet_id) ||
    !isNodeId(raw.from) ||
    !isNodeId(raw.to) ||
    typeof raw.kind !== "string" ||
    !RPC_KINDS.has(raw.kind as RaftRpcKind) ||
    !isU32(raw.term) ||
    !isU32(raw.sent_at_ms) ||
    !isU32(raw.deliver_at_ms) ||
    !isU32(raw.entries_count) ||
    raw.entries_count > 255 ||
    (raw.granted_or_ok !== null && typeof raw.granted_or_ok !== "boolean")
  ) {
    return err("invalid_schema", "invalid raft packet fields");
  }
  return ok({
    packet_id: raw.packet_id,
    from: raw.from,
    to: raw.to,
    kind: raw.kind as RaftRpcKind,
    term: raw.term,
    sent_at_ms: raw.sent_at_ms,
    deliver_at_ms: raw.deliver_at_ms,
    entries_count: raw.entries_count,
    granted_or_ok: raw.granted_or_ok as boolean | null,
  });
}

function parseEventRecord(raw: unknown): Result<RaftEventRecord, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft event must be an object");
  }
  if (
    !isNonNegSafeInt(raw.seq) ||
    !isU32(raw.at_ms) ||
    !isU32(raw.term) ||
    (raw.node_id !== null && !isNodeId(raw.node_id)) ||
    typeof raw.kind !== "string" ||
    !EVENT_KINDS.has(raw.kind as RaftEventKind) ||
    typeof raw.summary !== "string" ||
    utf8ByteLen(raw.summary) > RAFT_MAX_EVENT_SUMMARY_BYTES
  ) {
    return err("invalid_schema", "invalid raft event fields");
  }
  return ok({
    seq: raw.seq,
    at_ms: raw.at_ms,
    term: raw.term,
    node_id: raw.node_id as number | null,
    kind: raw.kind as RaftEventKind,
    summary: raw.summary,
  });
}

function parseScheduledFault(raw: unknown): Result<RaftScheduledFault, CodecError> {
  if (!isRecord(raw) || !isU32(raw.at_ms)) {
    return err("invalid_schema", "invalid scheduled fault");
  }
  const act = validateRaftChaosAction(raw.action);
  if (!act.ok) {
    return act;
  }
  return ok({ at_ms: raw.at_ms, action: act.value });
}

export function parseRaftStateSnapshot(raw: unknown): Result<RaftStateSnapshot, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft_snapshot must be an object");
  }
  if (
    !isNonNegSafeInt(raw.seed) ||
    !isU32(raw.tick_ms) ||
    typeof raw.state_digest_hex !== "string" ||
    raw.state_digest_hex.length !== RAFT_DIGEST_HEX_LEN ||
    !HEX_16_LOWER_RE.test(raw.state_digest_hex) ||
    typeof raw.partition_active !== "boolean" ||
    !isU32(raw.delay_ms) ||
    raw.delay_ms > RAFT_MAX_DELAY_MS ||
    typeof raw.drop_rate_pct !== "number" ||
    !Number.isSafeInteger(raw.drop_rate_pct) ||
    raw.drop_rate_pct < 0 ||
    raw.drop_rate_pct > RAFT_MAX_DROP_RATE_PCT ||
    typeof raw.alive_count !== "number" ||
    !Number.isSafeInteger(raw.alive_count) ||
    raw.alive_count < 0 ||
    raw.alive_count > RAFT_NODE_COUNT ||
    typeof raw.quorum_available !== "boolean" ||
    (raw.current_leader !== null && !isNodeId(raw.current_leader)) ||
    !isU32(raw.highest_term) ||
    !isU32(raw.committed_count) ||
    !isU32(raw.elections_started) ||
    !isU32(raw.leader_changes) ||
    !isU32(raw.rollbacks_count) ||
    !isNonNegSafeInt(raw.packets_sent) ||
    !isNonNegSafeInt(raw.packets_delivered) ||
    !isNonNegSafeInt(raw.packets_dropped_partition) ||
    !isNonNegSafeInt(raw.packets_dropped_fault) ||
    !isNonNegSafeInt(raw.packets_dropped_overflow) ||
    !isU32(raw.inflight_count) ||
    raw.inflight_count > RAFT_MAX_INFLIGHT_PACKETS ||
    !Array.isArray(raw.nodes) ||
    raw.nodes.length !== RAFT_NODE_COUNT ||
    !Array.isArray(raw.inflight_packets) ||
    raw.inflight_packets.length > RAFT_SNAPSHOT_PACKETS_CAP ||
    !Array.isArray(raw.recent_events) ||
    raw.recent_events.length > RAFT_RECENT_EVENTS_CAP ||
    !Array.isArray(raw.recorded_faults) ||
    raw.recorded_faults.length > RAFT_MAX_REPLAY_ACTIONS
  ) {
    return err("invalid_schema", "invalid raft_snapshot fields");
  }

  const nodes: RaftNodeView[] = [];
  for (const n of raw.nodes) {
    const p = parseNodeView(n);
    if (!p.ok) {
      return p;
    }
    nodes.push(p.value);
  }
  const inflight_packets: RaftPacketView[] = [];
  for (const pkt of raw.inflight_packets) {
    const p = parsePacketView(pkt);
    if (!p.ok) {
      return p;
    }
    inflight_packets.push(p.value);
  }
  const recent_events: RaftEventRecord[] = [];
  for (const ev of raw.recent_events) {
    const p = parseEventRecord(ev);
    if (!p.ok) {
      return p;
    }
    recent_events.push(p.value);
  }
  const recorded_faults: RaftScheduledFault[] = [];
  for (const f of raw.recorded_faults) {
    const p = parseScheduledFault(f);
    if (!p.ok) {
      return p;
    }
    recorded_faults.push(p.value);
  }

  return ok({
    seed: raw.seed,
    tick_ms: raw.tick_ms,
    state_digest_hex: raw.state_digest_hex,
    partition_active: raw.partition_active,
    delay_ms: raw.delay_ms,
    drop_rate_pct: raw.drop_rate_pct,
    alive_count: raw.alive_count,
    quorum_available: raw.quorum_available,
    current_leader: raw.current_leader as number | null,
    highest_term: raw.highest_term,
    committed_count: raw.committed_count,
    elections_started: raw.elections_started,
    leader_changes: raw.leader_changes,
    rollbacks_count: raw.rollbacks_count,
    packets_sent: raw.packets_sent,
    packets_delivered: raw.packets_delivered,
    packets_dropped_partition: raw.packets_dropped_partition,
    packets_dropped_fault: raw.packets_dropped_fault,
    packets_dropped_overflow: raw.packets_dropped_overflow,
    inflight_count: raw.inflight_count,
    nodes,
    inflight_packets,
    recent_events,
    recorded_faults,
  });
}

export function parseRaftActionAck(raw: unknown): Result<RaftActionAck, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft_action_result must be an object");
  }
  if (
    typeof raw.action_label !== "string" ||
    utf8ByteLen(raw.action_label) < 1 ||
    utf8ByteLen(raw.action_label) > RAFT_MAX_ACTION_LABEL_BYTES ||
    !isU32(raw.at_ms) ||
    !isU32(raw.term) ||
    (raw.affected_node !== null && !isNodeId(raw.affected_node)) ||
    (raw.log_index !== null && (!isU32(raw.log_index) || raw.log_index < 1)) ||
    typeof raw.committed !== "boolean"
  ) {
    return err("invalid_schema", "invalid raft_action_result fields");
  }
  return ok({
    action_label: raw.action_label,
    at_ms: raw.at_ms,
    term: raw.term,
    affected_node: raw.affected_node as number | null,
    log_index: raw.log_index as number | null,
    committed: raw.committed,
  });
}

export function parseRaftReplayOutcome(raw: unknown): Result<RaftReplayOutcome, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "raft_replay_result must be an object");
  }
  if (
    !isNonNegSafeInt(raw.seed) ||
    typeof raw.preset !== "string" ||
    !PRESETS.has(raw.preset as RaftScenarioPreset) ||
    !isU32(raw.horizon_ms) ||
    raw.horizon_ms < RAFT_MIN_REPLAY_HORIZON_MS ||
    raw.horizon_ms > RAFT_MAX_REPLAY_HORIZON_MS ||
    !isNonNegSafeInt(raw.elapsed_us) ||
    typeof raw.state_digest_hex !== "string" ||
    raw.state_digest_hex.length !== RAFT_DIGEST_HEX_LEN ||
    !HEX_16_LOWER_RE.test(raw.state_digest_hex) ||
    !isU32(raw.final_term) ||
    (raw.final_leader !== null && !isNodeId(raw.final_leader)) ||
    !isU32(raw.committed_count) ||
    !isU32(raw.elections_started) ||
    !isU32(raw.leader_changes) ||
    !isU32(raw.rollbacks_count) ||
    !isNonNegSafeInt(raw.packets_sent) ||
    !isNonNegSafeInt(raw.packets_delivered) ||
    !isNonNegSafeInt(raw.packets_dropped) ||
    typeof raw.safety_verified !== "boolean" ||
    !Array.isArray(raw.final_nodes) ||
    raw.final_nodes.length !== RAFT_NODE_COUNT ||
    !Array.isArray(raw.trace) ||
    raw.trace.length > RAFT_MAX_REPLAY_EVENTS
  ) {
    return err("invalid_schema", "invalid raft_replay_result fields");
  }

  const final_nodes: RaftNodeView[] = [];
  for (const n of raw.final_nodes) {
    const p = parseNodeView(n);
    if (!p.ok) {
      return p;
    }
    final_nodes.push(p.value);
  }
  const trace: RaftEventRecord[] = [];
  for (const ev of raw.trace) {
    const p = parseEventRecord(ev);
    if (!p.ok) {
      return p;
    }
    trace.push(p.value);
  }

  return ok({
    seed: raw.seed,
    preset: raw.preset as RaftScenarioPreset,
    horizon_ms: raw.horizon_ms,
    elapsed_us: raw.elapsed_us,
    state_digest_hex: raw.state_digest_hex,
    final_term: raw.final_term,
    final_leader: raw.final_leader as number | null,
    committed_count: raw.committed_count,
    elections_started: raw.elections_started,
    leader_changes: raw.leader_changes,
    rollbacks_count: raw.rollbacks_count,
    packets_sent: raw.packets_sent,
    packets_delivered: raw.packets_delivered,
    packets_dropped: raw.packets_dropped,
    safety_verified: raw.safety_verified,
    final_nodes,
    trace,
  });
}
