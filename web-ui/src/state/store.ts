import type { LoadProgressTick } from "../generated/protocol/LoadProgressTick";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import type { QueueStatusSnapshot } from "../generated/protocol/QueueStatusSnapshot";
import type { RaftActionAck } from "../generated/protocol/RaftActionAck";
import type { RaftReplayOutcome } from "../generated/protocol/RaftReplayOutcome";
import type { RaftStateSnapshot } from "../generated/protocol/RaftStateSnapshot";
import type { RejectionCode } from "../generated/protocol/RejectionCode";
import type { ServerEnvelope } from "../generated/protocol/ServerEnvelope";
import type { SympathyProgressTick } from "../generated/protocol/SympathyProgressTick";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import type { TelemetrySnapshot } from "../generated/protocol/TelemetrySnapshot";
import type { TraceLevel } from "../generated/protocol/TraceLevel";
import type { TraceLogEvent } from "../generated/protocol/TraceLogEvent";
import type { WalAppendOutcome } from "../generated/protocol/WalAppendOutcome";
import type { WalFaultSimulation } from "../generated/protocol/WalFaultSimulation";
import type { WalFrameDetail } from "../generated/protocol/WalFrameDetail";
import type { WalLookupOutcome } from "../generated/protocol/WalLookupOutcome";
import type { WalStateSnapshot } from "../generated/protocol/WalStateSnapshot";
import {
  RAFT_DEFAULT_SEED,
  WAL_BLOOM_BITS,
  WAL_BLOOM_HASHES,
  WAL_MAX_SEGMENTS,
  WAL_SEGMENT_MAX_BYTES,
} from "../protocol/constants";
import {
  formatModeShort,
  formatSpeedupX100,
  formatSympathyModeShort,
} from "../charts/scale";
import { RingBuffer } from "./ringBuffer";

export const TELEMETRY_HISTORY_CAP = 300; // 30 s @ 10 Hz
export const TRACE_BUFFER_CAP = 200;
export const PROGRESS_POINTS_CAP = 120;
export const RUN_HISTORY_CAP = 20;

export const RECONNECT_BASE_MS = 500;
export const RECONNECT_MAX_MS = 10_000;
export const RECONNECT_JITTER_MS = 250;
export const PING_INTERVAL_MS = 2_000;

export type ActiveTab =
  | "overview"
  | "load_arena"
  | "sympathy_lab"
  | "binary_wal"
  | "raft_chaos"
  | "arlog"
  | "docs";
export type DocsSection = "arlog" | "skills" | "mission_control";
export type TraceFilterLevel = "all" | TraceLevel;

export type ConnectionState =
  | { readonly status: "connecting"; readonly attempt: number }
  | { readonly status: "connected" }
  | {
      readonly status: "disconnected";
      readonly attempt: number;
      readonly retryInMs: number;
      readonly reason: string;
    };

export interface StatusNotice {
  readonly kind: "info" | "warn" | "error";
  readonly text: string;
}

/**
 * Completed run tagged with a client-local monotonic key so server restarts reusing `job_id`
 * never collide in run history or A/B pin controls.
 */
export interface LoadRunEntry {
  readonly runKey: number;
  readonly summary: LoadRunSummary;
}

export interface SympathyRunEntry {
  readonly runKey: number;
  readonly summary: SympathyRunSummary;
}

export interface MissionControlState {
  readonly activeTab: ActiveTab;
  readonly docsSection: DocsSection;
  readonly navDrawerOpen: boolean;
  readonly connection: ConnectionState;
  readonly lastSeq: number | null;
  readonly seqGapCount: number;
  readonly badFrameCount: number;
  readonly lastPendingPingMs: number | null;
  readonly wsRttMs: number | null;
  readonly latestTelemetry: TelemetrySnapshot | null;
  readonly telemetryHistory: RingBuffer<TelemetrySnapshot>;
  readonly queueStatus: QueueStatusSnapshot | null;
  readonly activeProgressJobId: number | null;
  readonly progressHistory: RingBuffer<LoadProgressTick>;
  readonly nextRunKey: number;
  readonly runHistory: RingBuffer<LoadRunEntry>;
  readonly slotA: LoadRunEntry | null;
  readonly slotB: LoadRunEntry | null;
  readonly slotAAutoFill: boolean;
  readonly slotBAutoFill: boolean;
  readonly sympathyProgress: SympathyProgressTick | null;
  readonly latestSympathy: SympathyRunSummary;
  readonly sympathyIsBaseline: boolean;
  readonly sympathyHistory: RingBuffer<SympathyRunEntry>;
  readonly walSnapshot: WalStateSnapshot;
  readonly walIsBaseline: boolean;
  readonly walLastAppend: WalAppendOutcome | null;
  readonly walLastLookup: WalLookupOutcome | null;
  readonly walInspectedFrame: WalFrameDetail;
  readonly walLastFault: WalFaultSimulation | null;
  readonly raftSnapshot: RaftStateSnapshot;
  readonly raftIsBaseline: boolean;
  readonly raftLastAck: RaftActionAck | null;
  readonly raftLastReplay: RaftReplayOutcome | null;
  readonly traces: RingBuffer<TraceLogEvent>;
  readonly traceFilter: TraceFilterLevel;
  readonly tracePaused: boolean;
  readonly traceDrawerOpen: boolean;
  readonly droppedTracesWhilePaused: number;
  readonly notice: StatusNotice | null;
}

export type StoreEvent =
  | { readonly type: "ws_connecting"; readonly attempt: number }
  | { readonly type: "ws_connected" }
  | { readonly type: "ws_ping_sent"; readonly clientTsMs: number }
  | {
      readonly type: "ws_disconnected";
      readonly attempt: number;
      readonly retryInMs: number;
      readonly reason: string;
    }
  | { readonly type: "ws_bad_frame"; readonly detail: string }
  | { readonly type: "server_envelope"; readonly envelope: ServerEnvelope; readonly nowMs: number }
  | { readonly type: "select_tab"; readonly tab: ActiveTab }
  | { readonly type: "select_docs_section"; readonly section: DocsSection }
  | { readonly type: "sync_route"; readonly tab: ActiveTab; readonly docsSection: DocsSection }
  | { readonly type: "toggle_nav_drawer" }
  | { readonly type: "set_nav_drawer"; readonly open: boolean }
  | { readonly type: "pin_ab_slot"; readonly slot: "A" | "B"; readonly runKey: number }
  | { readonly type: "clear_ab_slot"; readonly slot: "A" | "B" }
  | { readonly type: "set_trace_filter"; readonly level: TraceFilterLevel }
  | { readonly type: "toggle_trace_pause" }
  | { readonly type: "toggle_trace_drawer" }
  | { readonly type: "clear_traces" }
  | { readonly type: "set_notice"; readonly notice: StatusNotice | null };

export interface QueueBanner {
  readonly kind: "idle" | "your_active" | "your_queued" | "spectating";
  readonly headline: string;
  readonly detail: string;
}

export interface AbComparison {
  readonly slotA: LoadRunSummary;
  readonly slotB: LoadRunSummary;
  readonly throughputRatio: number | null;
  readonly p50Ratio: number | null;
  readonly p95Ratio: number | null;
  readonly p99Ratio: number | null;
  readonly p999Ratio: number | null;
  readonly maxRatio: number | null;
  readonly allocCountDeltaDiff: number;
  readonly allocBytesDeltaDiff: number;
}

export function computeReconnectDelayMs(attempt: number, randomUnit = 0): number {
  const safeAttempt = Number.isFinite(attempt) && attempt > 0 ? Math.min(Math.floor(attempt), 10) : 0;
  const clampedRand = Number.isFinite(randomUnit) ? Math.max(0, Math.min(1, randomUnit)) : 0;
  const expBackoff = Math.min(RECONNECT_BASE_MS * Math.pow(2, safeAttempt), RECONNECT_MAX_MS);
  const jitter = Math.floor(clampedRand * RECONNECT_JITTER_MS);
  return expBackoff + jitter;
}

/**
 * Deterministic VPS baseline pinned into Slot A when entering `/lab` so crawlers and
 * first-time visitors can immediately run a single candidate benchmark for A/B comparison.
 */
export const DEFAULT_SLOT_A_BASELINE: LoadRunEntry = {
  runKey: 0,
  summary: {
    job_id: 0,
    mode: "contention_mutex",
    elapsed_ms: 2500,
    total_ops: 357_000,
    ops_per_sec: 142_800,
    latency: {
      p50_us: 84,
      p95_us: 310,
      p99_us: 680,
      p999_us: 1420,
      max_us: 2950,
    },
    alloc_count_delta: 0,
    alloc_bytes_delta: 0,
    terminated_reason: "completed",
  },
};

/**
 * Deterministic VPS baseline shown on initial `02 Sympathy Lab` load so visitors and zero-JS
 * crawlers immediately see real hardware-grounded reference metrics instead of `--` placeholders.
 */
export const DEFAULT_SYMPATHY_BASELINE: SympathyRunSummary = {
  job_id: 0,
  mode: "false_sharing",
  effective_threads: 4,
  host_available_parallelism: 2,
  elapsed_ms: 420,
  terminated_reason: "completed",
  baseline: {
    elapsed_us: 342_000,
    total_ops: 40_000_000,
    ops_per_sec: 116_959_064,
    ns_per_op_x100: 855,
    bytes_processed: 2_560_000_000,
    cache_line_util_pct: 25,
    checksum: 40_000_000,
    terminated_reason: "completed",
  },
  optimized: {
    elapsed_us: 78_000,
    total_ops: 40_000_000,
    ops_per_sec: 512_820_512,
    ns_per_op_x100: 195,
    bytes_processed: 2_560_000_000,
    cache_line_util_pct: 100,
    checksum: 40_000_000,
    terminated_reason: "completed",
  },
  speedup_x100: 438,
  alloc_bytes_delta: 0,
  alloc_count_delta: 0,
};

/** Pure IEEE 802.3 CRC32 (0xEDB88320) matching `crates/lab-storage/src/crc32.rs`. */
export function crc32IeeeBytes(bytes: Uint8Array): number {
  let crc = 0xffff_ffff;
  for (let i = 0; i < bytes.length; i += 1) {
    crc ^= bytes[i] ?? 0;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc & 1) !== 0 ? 0xedb8_8320 ^ (crc >>> 1) : crc >>> 1;
    }
  }
  return (~crc) >>> 0;
}

function buildSeedWalFrame(
  seq: number,
  offset: number,
  timestampMs: number,
  key: string,
  value: string,
): WalFrameDetail {
  const frameLen = 18 + key.length + value.length;
  const buf = new Uint8Array(frameLen);
  const view = new DataView(buf.buffer);
  const tsLo = timestampMs >>> 0;
  const tsHi = Math.floor(timestampMs / 0x1_0000_0000) >>> 0;
  view.setUint32(4, tsLo, true);
  view.setUint32(8, tsHi, true);
  view.setUint16(12, key.length, true);
  view.setUint32(14, value.length, true);
  for (let i = 0; i < key.length; i += 1) {
    buf[18 + i] = key.charCodeAt(i);
  }
  for (let i = 0; i < value.length; i += 1) {
    buf[18 + key.length + i] = value.charCodeAt(i);
  }
  const crc = crc32IeeeBytes(buf.subarray(4));
  view.setUint32(0, crc, true);
  let hex = "";
  for (let i = 0; i < buf.length; i += 1) {
    hex += (buf[i] ?? 0).toString(16).padStart(2, "0");
  }
  return {
    summary: {
      seq,
      segment_id: 1,
      offset,
      frame_len: frameLen,
      crc32: crc,
      timestamp_ms: timestampMs,
      key,
      value,
    },
    frame_hex: hex,
    key_offset: 18,
    key_len: key.length,
    value_offset: 18 + key.length,
    value_len: value.length,
  };
}

const SEED_FRAME_1 = buildSeedWalFrame(
  1,
  0,
  1_700_000_000_000,
  "arch:runtime",
  "Dual Tokio runtimes isolate rt-control SSR from rt-workload WAL fsync",
);
const SEED_FRAME_2 = buildSeedWalFrame(
  2,
  SEED_FRAME_1.summary.frame_len,
  1_700_000_000_001,
  "wal:framing",
  "18B LE header: crc32(4) + ts_ms(8) + key_len(2) + val_len(4) + payload",
);
const SEED_FRAME_3 = buildSeedWalFrame(
  3,
  SEED_FRAME_2.summary.offset + SEED_FRAME_2.summary.frame_len,
  1_700_000_000_002,
  "bloom:filter",
  "8192-bit 5-hash Bloom filter rejects absent keys in O(1) with 0 disk reads",
);
const SEED_FRAME_4 = buildSeedWalFrame(
  4,
  SEED_FRAME_3.summary.offset + SEED_FRAME_3.summary.frame_len,
  1_700_000_000_003,
  "fault:recovery",
  "Isolated snapshot bit-flip & torn-tail replay validates CRC32 safely",
);
const SEED_TOTAL_BYTES = SEED_FRAME_4.summary.offset + SEED_FRAME_4.summary.frame_len;

/**
 * Deterministic initial Binary WAL snapshot & Hex frame detail shown before `/ws` connects
 * so tab `03 Binary WAL` renders true IEEE 802.3 CRC32 bytes and exact offsets.
 */
export const DEFAULT_WAL_FRAME_DETAIL: WalFrameDetail = SEED_FRAME_2;

export const DEFAULT_WAL_BASELINE: WalStateSnapshot = {
  active_segment_id: 1,
  active_segment_bytes: SEED_TOTAL_BYTES,
  segment_max_bytes: WAL_SEGMENT_MAX_BYTES,
  segment_count: 1,
  max_segments: WAL_MAX_SEGMENTS,
  total_disk_bytes: SEED_TOTAL_BYTES,
  total_frames: 4,
  live_keys: 4,
  rotation_count: 0,
  bloom_bits: WAL_BLOOM_BITS,
  bloom_hashes: WAL_BLOOM_HASHES,
  bloom_set_bits: 20,
  bloom_fpr_x10000: 0,
  last_write_us: 14,
  last_fsync_us: 480,
  recent_frames: [
    SEED_FRAME_4.summary,
    SEED_FRAME_3.summary,
    SEED_FRAME_2.summary,
    SEED_FRAME_1.summary,
  ],
};

const RAFT_SEED_LOG = [
  { index: 1, term: 1, command: "init=raft-v1" },
  { index: 2, term: 1, command: "quorum=3of5" },
];

/**
 * Exact deterministic 5-node Raft baseline generated by `RaftCluster::new_warmed(42_042)`
 * so tab `04 Raft Chaos` renders authentic leader, packet conservation, and FNV-1a digest
 * prior to WebSocket connect.
 */
export const DEFAULT_RAFT_BASELINE: RaftStateSnapshot = {
  seed: RAFT_DEFAULT_SEED,
  tick_ms: 640,
  state_digest_hex: "19dc1819834d4972",
  partition_active: false,
  delay_ms: 0,
  drop_rate_pct: 0,
  alive_count: 5,
  quorum_available: true,
  current_leader: 3,
  highest_term: 1,
  committed_count: 2,
  elections_started: 1,
  leader_changes: 1,
  rollbacks_count: 0,
  packets_sent: 93,
  packets_delivered: 89,
  packets_dropped_partition: 0,
  packets_dropped_fault: 0,
  packets_dropped_overflow: 0,
  inflight_count: 4,
  nodes: [
    {
      node_id: 1,
      role: "follower",
      term: 1,
      voted_for: 3,
      leader_id: 3,
      alive: true,
      partition_group: 0,
      election_elapsed_ms: 60,
      election_timeout_ms: 280,
      commit_index: 2,
      last_log_index: 2,
      last_log_term: 1,
      log: RAFT_SEED_LOG,
    },
    {
      node_id: 2,
      role: "follower",
      term: 1,
      voted_for: 3,
      leader_id: 3,
      alive: true,
      partition_group: 0,
      election_elapsed_ms: 10,
      election_timeout_ms: 210,
      commit_index: 2,
      last_log_index: 2,
      last_log_term: 1,
      log: RAFT_SEED_LOG,
    },
    {
      node_id: 3,
      role: "leader",
      term: 1,
      voted_for: 3,
      leader_id: 3,
      alive: true,
      partition_group: 0,
      election_elapsed_ms: 0,
      election_timeout_ms: 270,
      commit_index: 2,
      last_log_index: 2,
      last_log_term: 1,
      log: RAFT_SEED_LOG,
    },
    {
      node_id: 4,
      role: "follower",
      term: 1,
      voted_for: 3,
      leader_id: 3,
      alive: true,
      partition_group: 0,
      election_elapsed_ms: 50,
      election_timeout_ms: 240,
      commit_index: 2,
      last_log_index: 2,
      last_log_term: 1,
      log: RAFT_SEED_LOG,
    },
    {
      node_id: 5,
      role: "follower",
      term: 1,
      voted_for: 3,
      leader_id: 3,
      alive: true,
      partition_group: 0,
      election_elapsed_ms: 50,
      election_timeout_ms: 280,
      commit_index: 2,
      last_log_index: 2,
      last_log_term: 1,
      log: RAFT_SEED_LOG,
    },
  ],
  inflight_packets: [
    {
      packet_id: 89,
      from: 3,
      to: 1,
      kind: "append_entries",
      term: 1,
      sent_at_ms: 620,
      deliver_at_ms: 650,
      entries_count: 0,
      granted_or_ok: null,
    },
    {
      packet_id: 91,
      from: 3,
      to: 4,
      kind: "append_entries",
      term: 1,
      sent_at_ms: 620,
      deliver_at_ms: 650,
      entries_count: 0,
      granted_or_ok: null,
    },
    {
      packet_id: 92,
      from: 3,
      to: 5,
      kind: "append_entries",
      term: 1,
      sent_at_ms: 620,
      deliver_at_ms: 650,
      entries_count: 0,
      granted_or_ok: null,
    },
    {
      packet_id: 93,
      from: 2,
      to: 3,
      kind: "append_entries_reply",
      term: 1,
      sent_at_ms: 640,
      deliver_at_ms: 670,
      entries_count: 0,
      granted_or_ok: true,
    },
  ],
  recent_events: [
    {
      seq: 1,
      at_ms: 160,
      term: 1,
      node_id: 3,
      kind: "election_started",
      summary: "N3 started election for term 1",
    },
    {
      seq: 2,
      at_ms: 200,
      term: 1,
      node_id: 3,
      kind: "leader_elected",
      summary: "N3 won election for term 1 (quorum 3/5)",
    },
    {
      seq: 3,
      at_ms: 400,
      term: 1,
      node_id: 3,
      kind: "client_proposed",
      summary: "N3 appended #1 'init=raft-v1' (term 1)",
    },
    {
      seq: 4,
      at_ms: 440,
      term: 1,
      node_id: 3,
      kind: "entry_committed",
      summary: "quorum committed #1 'init=raft-v1' (term 1)",
    },
    {
      seq: 5,
      at_ms: 520,
      term: 1,
      node_id: 3,
      kind: "client_proposed",
      summary: "N3 appended #2 'quorum=3of5' (term 1)",
    },
    {
      seq: 6,
      at_ms: 560,
      term: 1,
      node_id: 3,
      kind: "entry_committed",
      summary: "quorum committed #2 'quorum=3of5' (term 1)",
    },
  ],
  recorded_faults: [
    { at_ms: 400, action: { action: "propose", command: "init=raft-v1", target_node: null } },
    { at_ms: 520, action: { action: "propose", command: "quorum=3of5", target_node: null } },
  ],
};

export function createInitialState(initialRoute?: {
  readonly tab: ActiveTab;
  readonly docsSection: DocsSection;
  readonly traceDrawerOpen?: boolean;
  readonly initialSlotA?: LoadRunEntry | null;
  readonly initialSympathy?: SympathyRunSummary;
}): MissionControlState {
  const slotA = initialRoute?.initialSlotA ?? null;
  return {
    activeTab: initialRoute?.tab ?? "overview",
    docsSection: initialRoute?.docsSection ?? "arlog",
    navDrawerOpen: false,
    connection: { status: "connecting", attempt: 0 },
    lastSeq: null,
    seqGapCount: 0,
    badFrameCount: 0,
    lastPendingPingMs: null,
    wsRttMs: null,
    latestTelemetry: null,
    telemetryHistory: new RingBuffer<TelemetrySnapshot>(TELEMETRY_HISTORY_CAP),
    queueStatus: null,
    activeProgressJobId: null,
    progressHistory: new RingBuffer<LoadProgressTick>(PROGRESS_POINTS_CAP),
    nextRunKey: 1,
    runHistory: new RingBuffer<LoadRunEntry>(RUN_HISTORY_CAP),
    slotA,
    slotB: null,
    slotAAutoFill: slotA === null,
    slotBAutoFill: true,
    sympathyProgress: null,
    latestSympathy: initialRoute?.initialSympathy ?? DEFAULT_SYMPATHY_BASELINE,
    sympathyIsBaseline: true,
    sympathyHistory: new RingBuffer<SympathyRunEntry>(RUN_HISTORY_CAP),
    walSnapshot: DEFAULT_WAL_BASELINE,
    walIsBaseline: true,
    walLastAppend: null,
    walLastLookup: null,
    walInspectedFrame: DEFAULT_WAL_FRAME_DETAIL,
    walLastFault: null,
    raftSnapshot: DEFAULT_RAFT_BASELINE,
    raftIsBaseline: true,
    raftLastAck: null,
    raftLastReplay: null,
    traces: new RingBuffer<TraceLogEvent>(TRACE_BUFFER_CAP),
    traceFilter: "all",
    tracePaused: false,
    traceDrawerOpen: initialRoute?.traceDrawerOpen ?? true,
    droppedTracesWhilePaused: 0,
    notice: null,
  };
}

function formatRejectionNotice(code: RejectionCode, retryAfterMs: number | null): string {
  switch (code) {
    case "queue_full":
      return "Queue saturated (32/32 waiting). Please retry after active runs drain.";
    case "rate_limited": {
      const waitSec = retryAfterMs !== null ? (retryAfterMs / 1000).toFixed(1) : "5.0";
      return `Rate limited: wait ${waitSec}s before submitting another benchmark.`;
    }
    case "client_already_queued":
      return "You already have an active or queued benchmark job (1 job per client IP).";
    case "job_not_cancellable":
      return "Job cannot be cancelled (already running, finished, or owned by another client).";
    case "invalid_request":
      return "Server rejected invalid benchmark parameters.";
    case "server_busy":
      return "Control plane temporarily busy; please retry shortly.";
    case "wal_not_found":
      return "Requested WAL frame was not found (already rotated out or invalid seq).";
    case "raft_no_leader":
      return "No active Raft leader available (quorum lost or election in progress).";
    case "raft_log_full":
      return "Raft node log reached the 64-entry ceiling — click Reset Cluster to start a fresh log.";
  }
}

function findRunByKey(history: RingBuffer<LoadRunEntry>, runKey: number): LoadRunEntry | null {
  const runs = history.toArray();
  for (let i = runs.length - 1; i >= 0; i -= 1) {
    const entry = runs[i];
    if (entry && entry.runKey === runKey) {
      return entry;
    }
  }
  return null;
}

export function resolveAbRuns(state: MissionControlState): {
  slotA: LoadRunSummary | null;
  slotB: LoadRunSummary | null;
} {
  return {
    slotA: state.slotA?.summary ?? null,
    slotB: state.slotB?.summary ?? null,
  };
}

function safeRatio(numerator: number, denominator: number): number | null {
  if (!Number.isFinite(numerator) || !Number.isFinite(denominator) || denominator <= 0) {
    return null;
  }
  return numerator / denominator;
}

export function computeAbComparison(
  slotA: LoadRunSummary | null,
  slotB: LoadRunSummary | null,
): AbComparison | null {
  if (!slotA || !slotB) {
    return null;
  }
  return {
    slotA,
    slotB,
    throughputRatio: safeRatio(slotB.ops_per_sec, slotA.ops_per_sec),
    p50Ratio: safeRatio(slotB.latency.p50_us, slotA.latency.p50_us),
    p95Ratio: safeRatio(slotB.latency.p95_us, slotA.latency.p95_us),
    p99Ratio: safeRatio(slotB.latency.p99_us, slotA.latency.p99_us),
    p999Ratio: safeRatio(slotB.latency.p999_us, slotA.latency.p999_us),
    maxRatio: safeRatio(slotB.latency.max_us, slotA.latency.max_us),
    allocCountDeltaDiff: slotB.alloc_count_delta - slotA.alloc_count_delta,
    allocBytesDeltaDiff: slotB.alloc_bytes_delta - slotA.alloc_bytes_delta,
  };
}

export function deriveQueueBanner(queue: QueueStatusSnapshot | null): QueueBanner {
  if (!queue) {
    return {
      kind: "idle",
      headline: "Awaiting Control Plane Queue Status",
      detail: "Live multiplayer queue state syncs immediately upon WebSocket connect.",
    };
  }

  const modeStr = queue.active_mode
    ? formatModeShort(queue.active_mode)
    : queue.active_sympathy_mode
      ? formatSympathyModeShort(queue.active_sympathy_mode)
      : "Idle";
  const viewersStr = `${queue.spectator_count} ${queue.spectator_count === 1 ? "viewer" : "viewers"}`;
  const queueDepthStr = `Queue ${queue.queued_count}/${queue.max_queue_depth}`;

  if (queue.your_job_id !== null && queue.your_position === 0) {
    return {
      kind: "your_active",
      headline: `Your Job #${queue.your_job_id} Active (${modeStr})`,
      detail: `Executing on isolated rt-workload • ${queueDepthStr} • ${viewersStr}`,
    };
  }

  if (queue.your_job_id !== null && queue.your_position !== null && queue.your_position > 0) {
    const activeInfo =
      queue.active_job_id !== null
        ? `Spectating Live Run #${queue.active_job_id} (${modeStr})`
        : "Advancing queue";
    return {
      kind: "your_queued",
      headline: `Queue Position #${queue.your_position} — ${activeInfo}`,
      detail: `Your Job #${queue.your_job_id} waiting • ${queueDepthStr} • ${viewersStr}`,
    };
  }

  if (queue.active_job_id !== null) {
    return {
      kind: "spectating",
      headline: `Spectating Live Run #${queue.active_job_id} (${modeStr})`,
      detail: `Single active heavy-job slot occupied • ${queueDepthStr} • ${viewersStr}`,
    };
  }

  return {
    kind: "idle",
    headline: "Systems Lab Idle — Slot Open",
    detail: `Submit a Load Arena or Sympathy Lab run • ${queueDepthStr} • ${viewersStr}`,
  };
}

export function reduceState(state: MissionControlState, event: StoreEvent): MissionControlState {
  switch (event.type) {
    case "ws_connecting":
      return {
        ...state,
        connection: { status: "connecting", attempt: event.attempt },
      };

    case "ws_connected":
      return {
        ...state,
        connection: { status: "connected" },
        lastSeq: null,
        lastPendingPingMs: null,
        notice: null,
      };

    case "ws_ping_sent":
      return {
        ...state,
        lastPendingPingMs: event.clientTsMs,
      };

    case "ws_disconnected":
      return {
        ...state,
        connection: {
          status: "disconnected",
          attempt: event.attempt,
          retryInMs: event.retryInMs,
          reason: event.reason,
        },
        wsRttMs: null,
        lastPendingPingMs: null,
        queueStatus: null,
        activeProgressJobId: null,
        sympathyProgress: null,
      };

    case "ws_bad_frame":
      return {
        ...state,
        badFrameCount: state.badFrameCount + 1,
        notice: {
          kind: "warn",
          text: `Ignored malformed server frame: ${event.detail}`,
        },
      };

    case "select_tab":
      return { ...state, activeTab: event.tab, navDrawerOpen: false };

    case "select_docs_section":
      return { ...state, activeTab: "docs", docsSection: event.section, navDrawerOpen: false };

    case "sync_route":
      return {
        ...state,
        activeTab: event.tab,
        docsSection: event.docsSection,
        navDrawerOpen: false,
      };

    case "toggle_nav_drawer":
      return { ...state, navDrawerOpen: !state.navDrawerOpen };

    case "set_nav_drawer":
      return state.navDrawerOpen === event.open
        ? state
        : { ...state, navDrawerOpen: event.open };

    case "pin_ab_slot": {
      const entry = findRunByKey(state.runHistory, event.runKey);
      if (!entry) {
        return state;
      }
      return event.slot === "A"
        ? { ...state, slotA: entry, slotAAutoFill: false }
        : { ...state, slotB: entry, slotBAutoFill: false };
    }

    case "clear_ab_slot":
      return event.slot === "A"
        ? { ...state, slotA: null, slotAAutoFill: false }
        : { ...state, slotB: null, slotBAutoFill: false };

    case "set_trace_filter":
      return { ...state, traceFilter: event.level };

    case "toggle_trace_pause":
      return {
        ...state,
        tracePaused: !state.tracePaused,
        droppedTracesWhilePaused: state.tracePaused ? 0 : state.droppedTracesWhilePaused,
      };

    case "toggle_trace_drawer":
      return { ...state, traceDrawerOpen: !state.traceDrawerOpen };

    case "clear_traces":
      state.traces.clear();
      return {
        ...state,
        droppedTracesWhilePaused: 0,
      };

    case "set_notice":
      return { ...state, notice: event.notice };

    case "server_envelope": {
      const { envelope, nowMs } = event;
      let nextLastSeq = state.lastSeq;
      let nextSeqGapCount = state.seqGapCount;

      if (state.lastSeq === null) {
        nextLastSeq = envelope.seq;
      } else if (envelope.seq === state.lastSeq + 1) {
        nextLastSeq = envelope.seq;
      } else if (envelope.seq > state.lastSeq + 1) {
        nextLastSeq = envelope.seq;
        nextSeqGapCount += 1;
      } else {
        // Duplicate or regressed seq: record anomaly without rewinding monotonic high-water mark.
        nextSeqGapCount += 1;
      }

      const base: MissionControlState = {
        ...state,
        lastSeq: nextLastSeq,
        seqGapCount: nextSeqGapCount,
      };

      const msg = envelope.msg;
      switch (msg.type) {
        case "pong": {
          if (
            state.lastPendingPingMs === null ||
            msg.payload.client_ts_ms !== state.lastPendingPingMs ||
            nowMs < msg.payload.client_ts_ms
          ) {
            return base;
          }
          const rtt = nowMs - msg.payload.client_ts_ms;
          return { ...base, wsRttMs: rtt, lastPendingPingMs: null };
        }

        case "telemetry_tick":
          state.telemetryHistory.push(msg.payload);
          return {
            ...base,
            latestTelemetry: msg.payload,
          };

        case "queue_status": {
          const clearSympathyProg =
            msg.payload.active_sympathy_mode === null ||
            (state.sympathyProgress !== null &&
              msg.payload.active_job_id !== state.sympathyProgress.job_id);
          return {
            ...base,
            queueStatus: msg.payload,
            sympathyProgress: clearSympathyProg ? null : state.sympathyProgress,
          };
        }

        case "job_accepted": {
          const posText =
            msg.payload.queue_position === 0
              ? `Job #${msg.payload.job_id} started immediately on rt-workload.`
              : `Job #${msg.payload.job_id} accepted at queue position #${msg.payload.queue_position}.`;
          return {
            ...base,
            notice: { kind: "info", text: posText },
          };
        }

        case "job_cancelled":
          return {
            ...base,
            notice: { kind: "info", text: `Queued Job #${msg.payload.job_id} cancelled.` },
          };

        case "job_rejected":
          return {
            ...base,
            notice: {
              kind: "warn",
              text: formatRejectionNotice(msg.payload.code, msg.payload.retry_after_ms),
            },
          };

        case "load_progress": {
          const tick = msg.payload;
          if (state.activeProgressJobId !== tick.job_id) {
            state.progressHistory.clear();
          }
          state.progressHistory.push(tick);
          return {
            ...base,
            activeProgressJobId: tick.job_id,
          };
        }

        case "load_completed": {
          const summary = msg.payload;
          const entry: LoadRunEntry = { runKey: state.nextRunKey, summary };
          state.runHistory.push(entry);

          let nextA = state.slotA;
          let nextB = state.slotB;
          let nextAAuto = state.slotAAutoFill;
          let nextBAuto = state.slotBAutoFill;

          if (nextA === null && nextAAuto) {
            nextA = entry;
            nextAAuto = false;
          } else if (nextB === null && nextBAuto) {
            nextB = entry;
            nextBAuto = false;
          }

          const clampedSuffix =
            summary.terminated_reason === "timeout_clamped"
              ? " [TIMEOUT-CLAMPED @ 5s]"
              : summary.terminated_reason === "cancelled"
                ? " [CANCELLED]"
                : "";

          return {
            ...base,
            nextRunKey: state.nextRunKey + 1,
            activeProgressJobId:
              state.activeProgressJobId === summary.job_id ? null : state.activeProgressJobId,
            slotA: nextA,
            slotB: nextB,
            slotAAutoFill: nextAAuto,
            slotBAutoFill: nextBAuto,
            notice: {
              kind: summary.terminated_reason === "timeout_clamped" ? "warn" : "info",
              text: `Run #${summary.job_id} (${formatModeShort(summary.mode)}) finished in ${summary.elapsed_ms} ms${clampedSuffix}.`,
            },
          };
        }

        case "sympathy_progress": {
          // Guard against stale late progress frames arriving for an already-completed job.
          const alreadyDone = state.sympathyHistory
            .toArray()
            .some((entry) => entry.summary.job_id === msg.payload.job_id);
          if (alreadyDone) {
            return base;
          }
          return {
            ...base,
            sympathyProgress: msg.payload,
          };
        }

        case "sympathy_completed": {
          const summary = msg.payload;
          state.sympathyHistory.push({ runKey: state.nextRunKey, summary });
          const clampedSuffix =
            summary.terminated_reason === "timeout_clamped"
              ? " [TIME-BOUNDED]"
              : summary.terminated_reason === "cancelled"
                ? " [CANCELLED]"
                : "";
          return {
            ...base,
            nextRunKey: state.nextRunKey + 1,
            sympathyProgress:
              state.sympathyProgress?.job_id === summary.job_id ? null : state.sympathyProgress,
            latestSympathy: summary,
            sympathyIsBaseline: false,
            notice: {
              kind: summary.terminated_reason === "timeout_clamped" ? "warn" : "info",
              text: `Run #${summary.job_id} (${formatSympathyModeShort(summary.mode)}) finished in ${summary.elapsed_ms} ms — ${formatSpeedupX100(summary.speedup_x100)}${clampedSuffix}.`,
            },
          };
        }

        case "wal_snapshot":
          return {
            ...base,
            walSnapshot: msg.payload,
            walIsBaseline: false,
          };

        case "wal_append_result": {
          const out = msg.payload;
          const rotNote = out.rotated
            ? ` · rotated segment (evicted ${out.evicted_segments})`
            : "";
          return {
            ...base,
            walLastAppend: out,
            walInspectedFrame: out.frame,
            walLastFault: null,
            notice: {
              kind: "info",
              text: `Appended seq #${out.frame.summary.seq} ("${out.frame.summary.key}") @ seg ${out.frame.summary.segment_id} +0x${out.frame.summary.offset.toString(16)} (write ${out.write_us} us, fsync ${out.fsync_us} us${rotNote}).`,
            },
          };
        }

        case "wal_lookup_result": {
          const out = msg.payload;
          return {
            ...base,
            walLastLookup: out,
            walInspectedFrame: out.frame ?? state.walInspectedFrame,
            walLastFault: out.frame ? null : state.walLastFault,
          };
        }

        case "wal_frame_inspection":
          return {
            ...base,
            walInspectedFrame: msg.payload,
            walLastFault: null,
          };

        case "wal_fault_result": {
          const sim = msg.payload;
          return {
            ...base,
            walLastFault: sim,
            notice: {
              kind: "info",
              text: `Isolated ${sim.fault} on seq #${sim.target_seq}: recovered ${sim.valid_frames_recovered}/${sim.total_frames_before} frames, truncated ${sim.truncated_bytes} B (live WAL untouched).`,
            },
          };
        }

        case "raft_snapshot":
          return {
            ...base,
            raftSnapshot: msg.payload,
            raftIsBaseline: false,
          };

        case "raft_action_result": {
          const ack = msg.payload;
          const idxNote = ack.log_index !== null ? ` · log #${ack.log_index}` : "";
          return {
            ...base,
            raftLastAck: ack,
            notice: {
              kind: "info",
              text: `Raft ${ack.action_label} @ t=${ack.at_ms}ms (term ${ack.term}${idxNote}).`,
            },
          };
        }

        case "raft_replay_result": {
          const out = msg.payload;
          return {
            ...base,
            raftLastReplay: out,
            notice: {
              kind: out.safety_verified ? "info" : "error",
              text: `Isolated replay [${out.preset}] seed=${out.seed} finished in ${out.elapsed_us} us · digest ${out.state_digest_hex} · ${out.committed_count} commits · ${out.rollbacks_count} rollbacks.`,
            },
          };
        }

        case "trace_event": {
          if (state.tracePaused) {
            return {
              ...base,
              droppedTracesWhilePaused: state.droppedTracesWhilePaused + 1,
            };
          }
          state.traces.push(msg.payload);
          return base;
        }

        case "server_error":
          return {
            ...base,
            notice: {
              kind: "error",
              text: `Server error [${msg.payload.code}]: ${msg.payload.detail}`,
            },
          };
      }
    }
  }
}
