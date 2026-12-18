import type { LoadProgressTick } from "../generated/protocol/LoadProgressTick";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import type { QueueStatusSnapshot } from "../generated/protocol/QueueStatusSnapshot";
import type { RejectionCode } from "../generated/protocol/RejectionCode";
import type { ServerEnvelope } from "../generated/protocol/ServerEnvelope";
import type { SympathyProgressTick } from "../generated/protocol/SympathyProgressTick";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import type { TelemetrySnapshot } from "../generated/protocol/TelemetrySnapshot";
import type { TraceLevel } from "../generated/protocol/TraceLevel";
import type { TraceLogEvent } from "../generated/protocol/TraceLogEvent";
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

export type ActiveTab = "overview" | "load_arena" | "sympathy_lab" | "arlog" | "docs";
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
