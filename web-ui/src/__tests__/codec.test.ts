import { describe, expect, it } from "vitest";
import type { ClientMessage } from "../generated/protocol/ClientMessage";
import type { ServerEnvelope } from "../generated/protocol/ServerEnvelope";
import type { ServerMessage } from "../generated/protocol/ServerMessage";
import { decodeServerEnvelope, encodeClientCommand } from "../protocol/codec";
import {
  MAX_LOAD_CONCURRENCY,
  MAX_LOAD_DURATION_MS,
  MAX_LOAD_PAYLOAD_BYTES,
  MAX_SERVER_FRAME_BYTES,
  MIN_LOAD_CONCURRENCY,
  MIN_LOAD_DURATION_MS,
  MIN_LOAD_PAYLOAD_BYTES,
  PROTOCOL_VERSION,
} from "../protocol/constants";

describe("Oracle 7: Browser Protocol Codec Fail-Closed Validation", () => {
  it("encodes all 3 ClientMessage variants with v=1 and valid bounds", () => {
    const messages: ClientMessage[] = [
      {
        type: "submit_load_job",
        payload: {
          mode: "contention_mutex",
          concurrency: MIN_LOAD_CONCURRENCY,
          duration_ms: MIN_LOAD_DURATION_MS,
          payload_bytes: MIN_LOAD_PAYLOAD_BYTES,
        },
      },
      {
        type: "submit_load_job",
        payload: {
          mode: "serialization_rkyv",
          concurrency: MAX_LOAD_CONCURRENCY,
          duration_ms: MAX_LOAD_DURATION_MS,
          payload_bytes: MAX_LOAD_PAYLOAD_BYTES,
        },
      },
      { type: "cancel_queued_job", payload: { job_id: 42 } },
      { type: "ping", payload: { client_ts_ms: 1_700_000_000_000 } },
    ];

    for (const msg of messages) {
      const res = encodeClientCommand(msg);
      expect(res.ok).toBe(true);
      if (res.ok) {
        const parsed = JSON.parse(res.value) as { v: number; msg: ClientMessage };
        expect(parsed.v).toBe(PROTOCOL_VERSION);
        expect(parsed.msg).toEqual(msg);
      }
    }
  });

  it("rejects out-of-bounds LoadJobRequest parameters locally before send", () => {
    const badPayloads = [
      { mode: "contention_mutex" as const, concurrency: 0, duration_ms: 500, payload_bytes: 128 },
      { mode: "contention_mutex" as const, concurrency: 65, duration_ms: 500, payload_bytes: 128 },
      { mode: "contention_rw_lock" as const, concurrency: 4, duration_ms: 249, payload_bytes: 128 },
      { mode: "contention_rw_lock" as const, concurrency: 4, duration_ms: 5001, payload_bytes: 128 },
      { mode: "serialization_json" as const, concurrency: 4, duration_ms: 500, payload_bytes: 63 },
      { mode: "serialization_json" as const, concurrency: 4, duration_ms: 500, payload_bytes: 4097 },
      { mode: "contention_lock_free" as const, concurrency: Number.NaN, duration_ms: 500, payload_bytes: 128 },
    ];

    for (const payload of badPayloads) {
      const res = encodeClientCommand({ type: "submit_load_job", payload });
      expect(res.ok).toBe(false);
      if (!res.ok) {
        expect(res.error.code).toBe("out_of_bounds");
      }
    }
  });

  it("decodes all 10 ServerMessage variants cleanly", () => {
    const validLatency = {
      p50_us: 10,
      p95_us: 25,
      p99_us: 60,
      p999_us: 120,
      max_us: 300,
    };

    const messages: ServerMessage[] = [
      { type: "pong", payload: { client_ts_ms: 1000, server_ts_ms: 1005 } },
      {
        type: "telemetry_tick",
        payload: {
          heap_in_use_bytes: 4_194_304,
          rss_bytes: null,
          alloc_ops_per_sec: 12_500,
          dealloc_ops_per_sec: 12_400,
          active_workload_tasks: 1,
          connected_peers: 7,
          uptime_ms: 95_000,
        },
      },
      {
        type: "queue_status",
        payload: {
          active_job_id: 1,
          active_mode: "contention_lock_free",
          active_sympathy_mode: null,
          queued_count: 2,
          max_queue_depth: 32,
          spectator_count: 5,
          your_job_id: 3,
          your_position: 2,
        },
      },
      { type: "job_accepted", payload: { job_id: 3, queue_position: 2 } },
      { type: "job_cancelled", payload: { job_id: 3 } },
      { type: "job_rejected", payload: { code: "rate_limited", retry_after_ms: 3500 } },
      {
        type: "load_progress",
        payload: {
          job_id: 1,
          mode: "contention_lock_free",
          elapsed_ms: 1200,
          total_ops: 500_000,
          ops_per_sec: 416_666,
          latency: validLatency,
        },
      },
      {
        type: "load_completed",
        payload: {
          job_id: 1,
          mode: "serialization_rkyv",
          elapsed_ms: 5000,
          terminated_reason: "timeout_clamped",
          total_ops: 2_000_000,
          ops_per_sec: 400_000,
          latency: validLatency,
          alloc_bytes_delta: -4096,
          alloc_count_delta: 0,
        },
      },
      {
        type: "trace_event",
        payload: {
          ts_us: 1_234_567,
          level: "warn",
          target: "server_control::ws",
          message: "slow consumer warning",
        },
      },
      {
        type: "server_error",
        payload: { code: "malformed_json", detail: "unexpected token" },
      },
    ];

    messages.forEach((msg, idx) => {
      const env: ServerEnvelope = { v: PROTOCOL_VERSION, seq: idx + 1, ts_ms: 1000 + idx, msg };
      const decoded = decodeServerEnvelope(JSON.stringify(env));
      expect(decoded.ok).toBe(true);
      if (decoded.ok) {
        expect(decoded.value).toEqual(env);
      }
    });
  });

  it("rejects oversized frames, wrong version, invalid JSON, unknown tag, and non-monotonic latency", () => {
    const oversized = " ".repeat(MAX_SERVER_FRAME_BYTES + 1);
    const rOversize = decodeServerEnvelope(oversized);
    expect(rOversize.ok).toBe(false);
    if (!rOversize.ok) {
      expect(rOversize.error.code).toBe("frame_too_large");
    }

    const rJson = decodeServerEnvelope("{not valid json");
    expect(rJson.ok).toBe(false);
    if (!rJson.ok) {
      expect(rJson.error.code).toBe("malformed_json");
    }

    const rVer = decodeServerEnvelope(
      JSON.stringify({ v: 2, seq: 1, ts_ms: 1, msg: { type: "job_cancelled", payload: { job_id: 1 } } }),
    );
    expect(rVer.ok).toBe(false);
    if (!rVer.ok) {
      expect(rVer.error.code).toBe("unsupported_version");
    }

    const rTag = decodeServerEnvelope(
      JSON.stringify({ v: 1, seq: 1, ts_ms: 1, msg: { type: "unknown_future_msg", payload: {} } }),
    );
    expect(rTag.ok).toBe(false);
    if (!rTag.ok) {
      expect(rTag.error.code).toBe("invalid_schema");
    }

    const rLatency = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 2,
        ts_ms: 10,
        msg: {
          type: "load_progress",
          payload: {
            job_id: 7,
            mode: "contention_mutex",
            elapsed_ms: 500,
            total_ops: 1000,
            ops_per_sec: 2000,
            latency: { p50_us: 100, p95_us: 50, p99_us: 120, p999_us: 200, max_us: 300 },
          },
        },
      }),
    );
    expect(rLatency.ok).toBe(false);
    if (!rLatency.ok) {
      expect(rLatency.error.code).toBe("invalid_latency_order");
    }
  });

  it("rejects multibyte UTF-8 byte-cap violations, elapsed_ms > 5000, u32 overflow, and queue consistency errors", () => {
    // 25_000 3-byte chars -> string.length <= 65_536, UTF-8 bytes = 75_000 > 65_536
    const multiByteFrame = "€".repeat(25_000);
    const rMulti = decodeServerEnvelope(multiByteFrame);
    expect(rMulti.ok).toBe(false);
    if (!rMulti.ok) {
      expect(rMulti.error.code).toBe("frame_too_large");
    }

    // Trace message with 100 3-byte chars (300 UTF-8 bytes > 256 B cap, though length == 100)
    const rTraceBytes = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 3,
        ts_ms: 10,
        msg: {
          type: "trace_event",
          payload: { ts_us: 1, level: "info", target: "ok", message: "€".repeat(100) },
        },
      }),
    );
    expect(rTraceBytes.ok).toBe(false);
    if (!rTraceBytes.ok) {
      expect(rTraceBytes.error.code).toBe("out_of_bounds");
    }

    // elapsed_ms > MAX_LOAD_DURATION_MS (5_000)
    const rElapsed = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 4,
        ts_ms: 10,
        msg: {
          type: "load_progress",
          payload: {
            job_id: 1,
            mode: "contention_mutex",
            elapsed_ms: 5_001,
            total_ops: 100,
            ops_per_sec: 100,
            latency: { p50_us: 1, p95_us: 2, p99_us: 3, p999_us: 4, max_us: 5 },
          },
        },
      }),
    );
    expect(rElapsed.ok).toBe(false);
    if (!rElapsed.ok) {
      expect(rElapsed.error.code).toBe("out_of_bounds");
    }

    // job_accepted queue_position > MAX_QUEUE_DEPTH -> out_of_bounds
    const rPos = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 5,
        ts_ms: 10,
        msg: { type: "job_accepted", payload: { job_id: 1, queue_position: 33 } },
      }),
    );
    expect(rPos.ok).toBe(false);
    if (!rPos.ok) {
      expect(rPos.error.code).toBe("out_of_bounds");
    }

    // u32 overflow in telemetry_tick
    const rU32 = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 6,
        ts_ms: 10,
        msg: {
          type: "telemetry_tick",
          payload: {
            heap_in_use_bytes: 0,
            rss_bytes: null,
            alloc_ops_per_sec: 0,
            dealloc_ops_per_sec: 0,
            active_workload_tasks: 0x1_0000_0000,
            connected_peers: 1,
            uptime_ms: 10,
          },
        },
      }),
    );
    expect(rU32.ok).toBe(false);
    if (!rU32.ok) {
      expect(rU32.error.code).toBe("out_of_bounds");
    }

    // queue_status cross-field violation: your_position == 0 without active_job_id
    const rQueue = decodeServerEnvelope(
      JSON.stringify({
        v: 1,
        seq: 7,
        ts_ms: 10,
        msg: {
          type: "queue_status",
          payload: {
            active_job_id: null,
            active_mode: null,
            queued_count: 0,
            max_queue_depth: 32,
            spectator_count: 1,
            your_job_id: 1,
            your_position: 0,
          },
        },
      }),
    );
    expect(rQueue.ok).toBe(false);
  });
});
