import { describe, expect, it } from "vitest";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import type { ServerMessage } from "../generated/protocol/ServerMessage";
import { PROTOCOL_VERSION } from "../protocol/constants";
import { RingBuffer } from "../state/ringBuffer";
import {
  PROGRESS_POINTS_CAP,
  RECONNECT_BASE_MS,
  RECONNECT_JITTER_MS,
  RECONNECT_MAX_MS,
  RUN_HISTORY_CAP,
  TELEMETRY_HISTORY_CAP,
  TRACE_BUFFER_CAP,
  computeAbComparison,
  computeReconnectDelayMs,
  createInitialState,
  deriveQueueBanner,
  reduceState,
  resolveAbRuns,
  type MissionControlState,
} from "../state/store";

function feedServerMsg(
  state: MissionControlState,
  seq: number,
  msg: ServerMessage,
  nowMs = 1_000,
): MissionControlState {
  return reduceState(state, {
    type: "server_envelope",
    envelope: { v: PROTOCOL_VERSION, seq, ts_ms: nowMs, msg },
    nowMs,
  });
}

function makeSummary(
  jobId: number,
  mode: LoadRunSummary["mode"],
  opsPerSec: number,
  p99Us: number,
  reason: LoadRunSummary["terminated_reason"] = "completed",
): LoadRunSummary {
  return {
    job_id: jobId,
    mode,
    elapsed_ms: 2500,
    terminated_reason: reason,
    total_ops: Math.round(opsPerSec * 2.5),
    ops_per_sec: opsPerSec,
    latency: {
      p50_us: Math.floor(p99Us / 4),
      p95_us: Math.floor(p99Us / 2),
      p99_us: p99Us,
      p999_us: p99Us * 2,
      max_us: p99Us * 4,
    },
    alloc_bytes_delta: mode === "serialization_json" ? 8192 : 0,
    alloc_count_delta: mode === "serialization_json" ? 5000 : 0,
  };
}

describe("Oracle 8: RingBuffer & Store Memory Ceiling", () => {
  it("RingBuffer enforces fixed O(1) capacity and preserves oldest->newest order", () => {
    const rb = new RingBuffer<number>(4);
    for (let i = 1; i <= 10; i += 1) {
      rb.push(i);
      expect(rb.length).toBeLessThanOrEqual(4);
    }
    expect(rb.toArray()).toEqual([7, 8, 9, 10]);
    expect(rb.latest()).toBe(10);
  });

  it("bounds telemetry, trace, progress, and run history strictly under heavy floods", () => {
    let state = createInitialState();
    let seq = 1;

    for (let i = 0; i < 10_000; i += 1) {
      state = feedServerMsg(state, seq++, {
        type: "telemetry_tick",
        payload: {
          heap_in_use_bytes: 1024 + i,
          rss_bytes: null,
          alloc_ops_per_sec: i,
          dealloc_ops_per_sec: i,
          active_workload_tasks: 0,
          connected_peers: 1,
          uptime_ms: i * 100,
        },
      });
    }
    expect(state.telemetryHistory.length).toBe(TELEMETRY_HISTORY_CAP);
    const telemetryArr = state.telemetryHistory.toArray();
    expect(telemetryArr[0]?.heap_in_use_bytes).toBe(1024 + (10_000 - TELEMETRY_HISTORY_CAP));
    expect(telemetryArr[telemetryArr.length - 1]?.heap_in_use_bytes).toBe(1024 + 9_999);

    for (let i = 0; i < 5_000; i += 1) {
      state = feedServerMsg(state, seq++, {
        type: "trace_event",
        payload: {
          ts_us: i,
          level: "info",
          target: "server_control",
          message: `trace-${i}`,
        },
      });
    }
    expect(state.traces.length).toBe(TRACE_BUFFER_CAP);
    expect(state.traces.toArray()[0]?.message).toBe(`trace-${5_000 - TRACE_BUFFER_CAP}`);
    expect(state.traces.latest()?.message).toBe("trace-4999");

    for (let i = 0; i < 1_000; i += 1) {
      state = feedServerMsg(state, seq++, {
        type: "load_progress",
        payload: {
          job_id: 99,
          mode: "contention_mutex",
          elapsed_ms: i * 5,
          total_ops: i * 100,
          ops_per_sec: 20_000,
          latency: { p50_us: 10, p95_us: 20, p99_us: 40, p999_us: 80, max_us: 160 },
        },
      });
    }
    expect(state.progressHistory.length).toBe(PROGRESS_POINTS_CAP);
    expect(state.progressHistory.toArray()[0]?.elapsed_ms).toBe((1_000 - PROGRESS_POINTS_CAP) * 5);

    for (let i = 1; i <= 100; i += 1) {
      state = feedServerMsg(state, seq++, {
        type: "load_completed",
        payload: makeSummary(i, "contention_lock_free", 100_000 + i, 20),
      });
    }
    expect(state.runHistory.length).toBe(RUN_HISTORY_CAP);
    expect(state.runHistory.toArray()[0]?.summary.job_id).toBe(100 - RUN_HISTORY_CAP + 1);
    expect(state.runHistory.latest()?.summary.job_id).toBe(100);
    // Pinned Slot A (#1) and Slot B (#2) survive eviction without stealth-overwrite!
    expect(state.slotA?.summary.job_id).toBe(1);
    expect(state.slotB?.summary.job_id).toBe(2);
  });
});

describe("Oracle 9: Queue/Spectator, Reconnect Backoff & Side-by-Side A/B Compare", () => {
  it("derives exact queue and spectator banners for all 4 multiplayer states", () => {
    expect(deriveQueueBanner(null).kind).toBe("idle");

    expect(
      deriveQueueBanner({
        active_job_id: 10,
        active_mode: "contention_mutex",
        active_sympathy_mode: null,
        queued_count: 2,
        max_queue_depth: 32,
        spectator_count: 8,
        your_job_id: 10,
        your_position: 0,
      }).kind,
    ).toBe("your_active");

    const queuedBanner = deriveQueueBanner({
      active_job_id: 10,
      active_mode: "contention_mutex",
      active_sympathy_mode: null,
      queued_count: 3,
      max_queue_depth: 32,
      spectator_count: 8,
      your_job_id: 12,
      your_position: 2,
    });
    expect(queuedBanner.kind).toBe("your_queued");
    expect(queuedBanner.headline).toContain("Queue Position #2");
    expect(queuedBanner.headline).toContain("Spectating Live Run #10");

    const specBanner = deriveQueueBanner({
      active_job_id: 10,
      active_mode: "serialization_rkyv",
      active_sympathy_mode: null,
      queued_count: 1,
      max_queue_depth: 32,
      spectator_count: 4,
      your_job_id: null,
      your_position: null,
    });
    expect(specBanner.kind).toBe("spectating");
    expect(specBanner.headline).toContain("Spectating Live Run #10");
  });

  it("auto-pins runs A/B, flags timeout_clamped, and computes exact comparison ratios", () => {
    let state = createInitialState();
    const runA = makeSummary(1, "serialization_json", 50_000, 400, "timeout_clamped");
    const runB = makeSummary(2, "serialization_rkyv", 250_000, 40, "completed");

    state = feedServerMsg(state, 1, { type: "load_completed", payload: runA });
    expect(state.notice?.kind).toBe("warn");
    expect(state.notice?.text).toContain("TIMEOUT-CLAMPED");

    state = feedServerMsg(state, 2, { type: "load_completed", payload: runB });

    const { slotA, slotB } = resolveAbRuns(state);
    expect(slotA?.job_id).toBe(1);
    expect(slotB?.job_id).toBe(2);

    const cmp = computeAbComparison(slotA, slotB);
    expect(cmp).not.toBeNull();
    expect(cmp?.throughputRatio).toBeCloseTo(5.0, 6);
    expect(cmp?.p99Ratio).toBeCloseTo(0.1, 6);
    expect(cmp?.allocCountDeltaDiff).toBe(-5000);
    expect(cmp?.allocBytesDeltaDiff).toBe(-8192);
  });

  it("bounds reconnect backoff strictly within [500, 10_250] ms across 20 attempts", () => {
    for (let attempt = 0; attempt < 20; attempt += 1) {
      const low = computeReconnectDelayMs(attempt, 0);
      const high = computeReconnectDelayMs(attempt, 1);
      expect(low).toBeGreaterThanOrEqual(RECONNECT_BASE_MS);
      expect(high).toBeLessThanOrEqual(RECONNECT_MAX_MS + RECONNECT_JITTER_MS);
      expect(high).toBeGreaterThanOrEqual(low);
    }
    expect(computeReconnectDelayMs(0, 0)).toBe(500);
    expect(computeReconnectDelayMs(1, 0)).toBe(1000);
    expect(computeReconnectDelayMs(19, 0)).toBe(10_000);
  });

  it("correlates Pong RTT, ignores unsolicited Pong, preserves monotonic seq, and isolates cross-reconnect job_id", () => {
    let state = createInitialState();
    state = reduceState(state, { type: "ws_connected" });

    // Unsolicited Pong (client_ts_ms: 0) without a matching sent ping must be ignored.
    state = feedServerMsg(state, 1, { type: "pong", payload: { client_ts_ms: 0, server_ts_ms: 1 } }, 1000);
    expect(state.wsRttMs).toBeNull();

    // Correlated Ping -> Pong computes exact RTT.
    state = reduceState(state, { type: "ws_ping_sent", clientTsMs: 950 });
    state = feedServerMsg(state, 2, { type: "pong", payload: { client_ts_ms: 950, server_ts_ms: 970 } }, 1000);
    expect(state.wsRttMs).toBe(50);

    // Regressed seq increments seqGapCount without rewinding high-water mark.
    state = feedServerMsg(state, 10, { type: "job_cancelled", payload: { job_id: 99 } }, 1010);
    expect(state.lastSeq).toBe(10);
    const gapsBeforeRegress = state.seqGapCount;
    state = feedServerMsg(state, 5, { type: "job_cancelled", payload: { job_id: 99 } }, 1020);
    expect(state.lastSeq).toBe(10);
    expect(state.seqGapCount).toBe(gapsBeforeRegress + 1);

    // Cross-reconnect job_id=1 must not concatenate onto pre-disconnect job_id=1 progress ticks.
    state = feedServerMsg(state, 11, {
      type: "load_progress",
      payload: {
        job_id: 1,
        mode: "contention_mutex",
        elapsed_ms: 500,
        total_ops: 1000,
        ops_per_sec: 2000,
        latency: { p50_us: 10, p95_us: 20, p99_us: 30, p999_us: 40, max_us: 50 },
      },
    });
    expect(state.progressHistory.length).toBe(1);

    state = reduceState(state, { type: "toggle_trace_pause" });
    state = feedServerMsg(state, 12, {
      type: "trace_event",
      payload: { ts_us: 100, level: "info", target: "test", message: "skipped" },
    });
    expect(state.traces.length).toBe(0);
    expect(state.droppedTracesWhilePaused).toBe(1);

    state = reduceState(state, {
      type: "ws_disconnected",
      attempt: 1,
      retryInMs: 500,
      reason: "closed (1006)",
    });
    expect(state.wsRttMs).toBeNull();
    expect(state.queueStatus).toBeNull();
    expect(state.activeProgressJobId).toBeNull();
    expect(state.connection.status).toBe("disconnected");

    // Reconnect after server restart: new job_id=1 clears old progress buffer cleanly.
    state = reduceState(state, { type: "ws_connected" });
    state = feedServerMsg(state, 1, {
      type: "load_progress",
      payload: {
        job_id: 1,
        mode: "serialization_rkyv",
        elapsed_ms: 100,
        total_ops: 500,
        ops_per_sec: 5000,
        latency: { p50_us: 1, p95_us: 2, p99_us: 3, p999_us: 4, max_us: 5 },
      },
    });
    expect(state.progressHistory.length).toBe(1);
    expect(state.progressHistory.latest()?.mode).toBe("serialization_rkyv");
  });
});
