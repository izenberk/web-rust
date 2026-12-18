import { describe, expect, it } from "vitest";
import { computeRaftNodePositions, packetProgress } from "../charts/raftCanvas";
import {
  decodeServerEnvelope,
  encodeClientCommand,
  validateRaftChaosAction,
  validateRaftReplayRequest,
  validateRaftResetRequest,
} from "../protocol/codec";
import { PROTOCOL_VERSION, RAFT_DEFAULT_SEED } from "../protocol/constants";
import { parseRaftDeepLink, routeToPathname } from "../router";
import { DEFAULT_RAFT_BASELINE, createInitialState, reduceState } from "../state/store";
import { parseStrictInt } from "../ui/raftView";

describe("04 Raft Chaos protocol codec, router, store, and canvas geometry", () => {
  it("validates and encodes valid Raft client commands", () => {
    const act = encodeClientCommand({
      type: "raft_action",
      payload: { action: "propose", command: "  set x=1  ", target_node: 2 },
    });
    expect(act.ok).toBe(true);
    if (act.ok) {
      expect(act.value).toContain('"command":"set x=1"');
      expect(act.value).toContain('"target_node":2');
    }

    const rst = encodeClientCommand({
      type: "raft_reset",
      payload: { seed: RAFT_DEFAULT_SEED },
    });
    expect(rst.ok).toBe(true);

    const rep = encodeClientCommand({
      type: "raft_replay",
      payload: {
        seed: 77,
        preset: "split_brain_rollback",
        horizon_ms: 3000,
        schedule: [],
      },
    });
    expect(rep.ok).toBe(true);
  });

  it("rejects out-of-bounds and non-ASCII Raft inputs fail-closed", () => {
    expect(validateRaftChaosAction({ action: "kill_node", node_id: 0 }).ok).toBe(false);
    expect(validateRaftChaosAction({ action: "restart_node", node_id: 6 }).ok).toBe(false);
    expect(
      validateRaftChaosAction({ action: "set_network_faults", delay_ms: 1001, drop_rate_pct: 0 })
        .ok,
    ).toBe(false);
    expect(
      validateRaftChaosAction({ action: "set_network_faults", delay_ms: 0, drop_rate_pct: 51 }).ok,
    ).toBe(false);
    expect(
      validateRaftChaosAction({ action: "propose", command: "bad\nline", target_node: null }).ok,
    ).toBe(false);
    expect(validateRaftResetRequest({ seed: -1 }).ok).toBe(false);
    expect(
      validateRaftReplayRequest({
        seed: 1,
        preset: "leader_failover",
        horizon_ms: 2000,
        schedule: [{ at_ms: 100, action: { action: "kill_leader" } }],
      }).ok,
    ).toBe(false);
  });

  it("decodes RaftSnapshot, RaftActionResult, and RaftReplayResult server frames", () => {
    const snapRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 1,
      ts_ms: 1000,
      msg: { type: "raft_snapshot", payload: DEFAULT_RAFT_BASELINE },
    });
    const decodedSnap = decodeServerEnvelope(snapRaw);
    expect(decodedSnap.ok).toBe(true);

    const state0 = createInitialState({ tab: "raft_chaos", docsSection: "arlog" });
    expect(state0.raftIsBaseline).toBe(true);
    if (decodedSnap.ok) {
      const state1 = reduceState(state0, {
        type: "server_envelope",
        envelope: decodedSnap.value,
        nowMs: 1000,
      });
      expect(state1.raftIsBaseline).toBe(false);
      expect(state1.raftSnapshot.seed).toBe(RAFT_DEFAULT_SEED);
    }

    const rejRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 2,
      ts_ms: 1100,
      msg: {
        type: "job_rejected",
        payload: { code: "raft_no_leader", retry_after_ms: null },
      },
    });
    const decodedRej = decodeServerEnvelope(rejRaw);
    expect(decodedRej.ok).toBe(true);
    if (decodedRej.ok) {
      const next = reduceState(state0, {
        type: "server_envelope",
        envelope: decodedRej.value,
        nowMs: 1100,
      });
      expect(next.notice?.kind).toBe("warn");
      expect(next.notice?.text).toContain("No active Raft leader");
    }
  });

  it("resolves /lab?tab=raft deep links and deterministic topology layouts", () => {
    expect(parseRaftDeepLink("?tab=raft")).toBe(true);
    expect(parseRaftDeepLink("?tab=raft_chaos")).toBe(true);
    expect(parseRaftDeepLink("?tab=consensus")).toBe(true);
    expect(parseRaftDeepLink("?tab=wal")).toBe(false);
    expect(routeToPathname("raft_chaos", "arlog")).toBe("/lab");

    const normalPos = computeRaftNodePositions(DEFAULT_RAFT_BASELINE.nodes, 640, 290, false);
    expect(normalPos.size).toBe(5);

    const splitNodes = DEFAULT_RAFT_BASELINE.nodes.map((n) => ({
      ...n,
      partition_group: n.node_id >= 4 ? 1 : 0,
    }));
    const splitPos = computeRaftNodePositions(splitNodes, 640, 290, true);
    expect((splitPos.get(1)?.x ?? 0) < (splitPos.get(4)?.x ?? 0)).toBe(true);

    const progress = packetProgress(
      {
        packet_id: 1,
        from: 1,
        to: 2,
        kind: "append_entries",
        term: 1,
        sent_at_ms: 100,
        deliver_at_ms: 200,
        entries_count: 1,
        granted_or_ok: null,
      },
      150,
    );
    expect(progress).toBeCloseTo(0.5, 5);
  });

  it("enforces baseline packet conservation, strict numeric parsing, and Rust/TS schema parity", () => {
    // 1. DEFAULT_RAFT_BASELINE matches exact RaftCluster::new_warmed(42_042) & conserves packets.
    const b = DEFAULT_RAFT_BASELINE;
    expect(b.state_digest_hex).toBe("19dc1819834d4972");
    expect(b.current_leader).toBe(3);
    expect(b.packets_sent).toBe(
      b.packets_delivered +
        b.packets_dropped_partition +
        b.packets_dropped_fault +
        b.packets_dropped_overflow +
        b.inflight_count,
    );

    // 2. Empty/whitespace numeric strings never silently coerce to 0.
    expect(Number.isNaN(parseStrictInt(""))).toBe(true);
    expect(Number.isNaN(parseStrictInt("   "))).toBe(true);
    expect(Number.isNaN(parseStrictInt("12.5"))).toBe(true);
    expect(parseStrictInt("42042")).toBe(42042);

    // 3. Reject non-sequential entry.index, commit_index > log.length, uppercase digest, and >128B UTF-8 summary.
    const badIndex = structuredClone(DEFAULT_RAFT_BASELINE);
    badIndex.nodes[0]!.log[0]!.index = 9;
    expect(
      decodeServerEnvelope(
        JSON.stringify({
          v: PROTOCOL_VERSION,
          seq: 10,
          ts_ms: 1000,
          msg: { type: "raft_snapshot", payload: badIndex },
        }),
      ).ok,
    ).toBe(false);

    const badCommit = structuredClone(DEFAULT_RAFT_BASELINE);
    badCommit.nodes[0]!.commit_index = 99;
    expect(
      decodeServerEnvelope(
        JSON.stringify({
          v: PROTOCOL_VERSION,
          seq: 11,
          ts_ms: 1000,
          msg: { type: "raft_snapshot", payload: badCommit },
        }),
      ).ok,
    ).toBe(false);

    const badDigest = { ...DEFAULT_RAFT_BASELINE, state_digest_hex: "19DC1819834D4972" };
    expect(
      decodeServerEnvelope(
        JSON.stringify({
          v: PROTOCOL_VERSION,
          seq: 12,
          ts_ms: 1000,
          msg: { type: "raft_snapshot", payload: badDigest },
        }),
      ).ok,
    ).toBe(false);

    const badUtf8Summary = structuredClone(DEFAULT_RAFT_BASELINE);
    badUtf8Summary.recent_events[0]!.summary = "é".repeat(70); // 70 chars, 140 UTF-8 bytes > 128 B
    expect(
      decodeServerEnvelope(
        JSON.stringify({
          v: PROTOCOL_VERSION,
          seq: 13,
          ts_ms: 1000,
          msg: { type: "raft_snapshot", payload: badUtf8Summary },
        }),
      ).ok,
    ).toBe(false);
  });
});
