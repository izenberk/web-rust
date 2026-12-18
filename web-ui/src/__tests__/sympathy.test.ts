import { describe, expect, it } from "vitest";
import type { ServerEnvelope } from "../generated/protocol/ServerEnvelope";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import { decodeServerEnvelope, encodeClientCommand } from "../protocol/codec";
import { PROTOCOL_VERSION } from "../protocol/constants";
import { parseSympathyDeepLink } from "../router";
import {
  DEFAULT_SYMPATHY_BASELINE,
  createInitialState,
  deriveQueueBanner,
  reduceState,
} from "../state/store";
import {
  deriveHostAdvisory,
  formatSympathySpeedupHeadline,
  sympathyTerminationBadge,
} from "../ui/sympathyView";

describe("Spec 20 Oracle 6 — Sympathy Lab codec, routing, store, and host advisory", () => {
  it("encodes valid SubmitSympathyJob frames and rejects out-of-bounds inputs", () => {
    const okFs = encodeClientCommand({
      type: "submit_sympathy_job",
      payload: { mode: "false_sharing", threads: 4, iterations_per_thread: 10_000_000 },
    });
    expect(okFs.ok).toBe(true);

    const okAos = encodeClientCommand({
      type: "submit_sympathy_job",
      payload: { mode: "aos_vs_soa", entity_count: 262_144, passes: 4 },
    });
    expect(okAos.ok).toBe(true);

    const badThreads = encodeClientCommand({
      type: "submit_sympathy_job",
      payload: { mode: "false_sharing", threads: 1, iterations_per_thread: 10_000_000 },
    });
    expect(badThreads.ok).toBe(false);

    const badEntities = encodeClientCommand({
      type: "submit_sympathy_job",
      payload: { mode: "aos_vs_soa", entity_count: 262_145, passes: 4 },
    });
    expect(badEntities.ok).toBe(false);
  });

  it("decodes SympathyProgress, SympathyCompleted, and cross-lab QueueStatus safely", () => {
    const queueEnv: ServerEnvelope = {
      v: PROTOCOL_VERSION,
      seq: 1,
      ts_ms: 1_700_000_000_000,
      msg: {
        type: "queue_status",
        payload: {
          active_job_id: 9,
          active_mode: null,
          active_sympathy_mode: "aos_vs_soa",
          queued_count: 1,
          max_queue_depth: 32,
          spectator_count: 4,
          your_job_id: null,
          your_position: null,
        },
      },
    };
    const decodedQueue = decodeServerEnvelope(JSON.stringify(queueEnv));
    expect(decodedQueue.ok).toBe(true);

    // Mutually exclusive active_mode + active_sympathy_mode must fail closed.
    const conflictingQueue = decodeServerEnvelope(
      JSON.stringify({
        ...queueEnv,
        msg: {
          type: "queue_status",
          payload: {
            ...queueEnv.msg.payload,
            active_mode: "contention_mutex",
            active_sympathy_mode: "false_sharing",
          },
        },
      }),
    );
    expect(conflictingQueue.ok).toBe(false);

    const summaryEnv: ServerEnvelope = {
      v: PROTOCOL_VERSION,
      seq: 2,
      ts_ms: 1_700_000_000_500,
      msg: {
        type: "sympathy_completed",
        payload: {
          ...DEFAULT_SYMPATHY_BASELINE,
          job_id: 9,
          mode: "aos_vs_soa",
          effective_threads: 1,
          speedup_x100: 312,
        },
      },
    };
    const decodedSummary = decodeServerEnvelope(JSON.stringify(summaryEnv));
    expect(decodedSummary.ok).toBe(true);
  });

  it("parses /lab?tab=sympathy deep links and falls back gracefully on invalid params", () => {
    expect(parseSympathyDeepLink("")).toEqual({ kind: "none" });
    expect(parseSympathyDeepLink("?tab=sympathy")).toEqual({ kind: "tab_only" });

    const validFs = parseSympathyDeepLink("?tab=sympathy&mode=false_sharing&threads=4&iterations=5000000");
    expect(validFs).toEqual({
      kind: "valid",
      request: { mode: "false_sharing", threads: 4, iterations_per_thread: 5_000_000 },
    });

    const validAos = parseSympathyDeepLink("?mode=aos_vs_soa&entities=131072&passes=8");
    expect(validAos).toEqual({
      kind: "valid",
      request: { mode: "aos_vs_soa", entity_count: 131_072, passes: 8 },
    });

    const invalid = parseSympathyDeepLink("?tab=sympathy&mode=false_sharing&threads=99");
    expect(invalid.kind).toBe("invalid");

    const whitespaceThreads = parseSympathyDeepLink("?tab=sympathy&mode=false_sharing&threads=%20");
    expect(whitespaceThreads.kind).toBe("invalid");
  });

  it("pre-populates baseline (zero placeholders), tracks live runs, and renders host advisory honestly", () => {
    let state = createInitialState({
      tab: "sympathy_lab",
      docsSection: "arlog",
      initialSympathy: DEFAULT_SYMPATHY_BASELINE,
    });
    expect(state.sympathyIsBaseline).toBe(true);
    expect(state.latestSympathy.speedup_x100).toBeGreaterThan(100);
    expect(state.latestSympathy.baseline.ns_per_op_x100).toBeGreaterThan(0);

    const banner = deriveQueueBanner({
      active_job_id: 14,
      active_mode: null,
      active_sympathy_mode: "false_sharing",
      queued_count: 0,
      max_queue_depth: 32,
      spectator_count: 2,
      your_job_id: null,
      your_position: null,
    });
    expect(banner.headline).toContain("Sympathy: False Sharing");

    const mutedSummary: SympathyRunSummary = {
      ...DEFAULT_SYMPATHY_BASELINE,
      job_id: 14,
      host_available_parallelism: 2,
      speedup_x100: 102,
    };
    state = reduceState(state, {
      type: "server_envelope",
      nowMs: 1_000,
      envelope: {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_000,
        msg: { type: "sympathy_completed", payload: mutedSummary },
      },
    });
    expect(state.sympathyIsBaseline).toBe(false);
    expect(state.sympathyHistory.length).toBe(1);

    // Host advisory appears for muted speedup (<= 1.05x) or 1-core False Sharing, and stays hidden for clear wins.
    expect(deriveHostAdvisory(mutedSummary)).toContain("Host advisory");
    expect(
      deriveHostAdvisory({
        ...DEFAULT_SYMPATHY_BASELINE,
        host_available_parallelism: 1,
        speedup_x100: 200,
      }),
    ).toContain("1 logical core");
    expect(deriveHostAdvisory(DEFAULT_SYMPATHY_BASELINE)).toBeNull();

    // MEDIUM-1 regression: honest slowdown (< 1.00x) and cancelled headlines & badges.
    expect(
      formatSympathySpeedupHeadline({
        ...DEFAULT_SYMPATHY_BASELINE,
        speedup_x100: 85,
      }),
    ).toBe("0.85x (slower)");
    expect(
      formatSympathySpeedupHeadline({
        ...DEFAULT_SYMPATHY_BASELINE,
        terminated_reason: "cancelled",
        speedup_x100: 0,
      }),
    ).toBe("Cancelled");
    expect(sympathyTerminationBadge("cancelled")).toEqual({
      label: "CANCELLED",
      cls: "term-badge term-err mono",
    });

    // HIGH-1 regression: stale late sympathy_progress for an already-completed job is ignored,
    // and idle queue_status clears any active progress bar.
    state = reduceState(state, {
      type: "server_envelope",
      nowMs: 1_100,
      envelope: {
        v: PROTOCOL_VERSION,
        seq: 2,
        ts_ms: 1_100,
        msg: {
          type: "sympathy_progress",
          payload: {
            job_id: 14,
            mode: "false_sharing",
            phase: "optimized",
            elapsed_ms: 400,
            progress_pct: 95,
            ops_completed: 38_000_000,
          },
        },
      },
    });
    expect(state.sympathyProgress).toBeNull();

    // Active progress for a new job #15 is cleared when queue_status returns idle.
    state = reduceState(state, {
      type: "server_envelope",
      nowMs: 1_200,
      envelope: {
        v: PROTOCOL_VERSION,
        seq: 3,
        ts_ms: 1_200,
        msg: {
          type: "sympathy_progress",
          payload: {
            job_id: 15,
            mode: "aos_vs_soa",
            phase: "baseline",
            elapsed_ms: 150,
            progress_pct: 25,
            ops_completed: 100_000,
          },
        },
      },
    });
    expect(state.sympathyProgress?.job_id).toBe(15);

    state = reduceState(state, {
      type: "server_envelope",
      nowMs: 1_300,
      envelope: {
        v: PROTOCOL_VERSION,
        seq: 4,
        ts_ms: 1_300,
        msg: {
          type: "queue_status",
          payload: {
            active_job_id: null,
            active_mode: null,
            active_sympathy_mode: null,
            queued_count: 0,
            max_queue_depth: 32,
            spectator_count: 1,
            your_job_id: null,
            your_position: null,
          },
        },
      },
    });
    expect(state.sympathyProgress).toBeNull();
  });
});
