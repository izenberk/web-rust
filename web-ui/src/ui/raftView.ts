import type { RaftChaosAction } from "../generated/protocol/RaftChaosAction";
import type { RaftReplayRequest } from "../generated/protocol/RaftReplayRequest";
import type { RaftResetRequest } from "../generated/protocol/RaftResetRequest";
import type { RaftScenarioPreset } from "../generated/protocol/RaftScenarioPreset";
import type { RaftStateSnapshot } from "../generated/protocol/RaftStateSnapshot";
import { drawRaftTopologyCanvas } from "../charts/raftCanvas";
import {
  validateRaftChaosAction,
  validateRaftReplayRequest,
  validateRaftResetRequest,
} from "../protocol/codec";
import {
  RAFT_DEFAULT_SEED,
  RAFT_MAX_REPLAY_HORIZON_MS,
  RAFT_MIN_REPLAY_HORIZON_MS,
} from "../protocol/constants";
import type { MissionControlState } from "../state/store";

export interface RaftViewActions {
  readonly sendAction: (action: RaftChaosAction) => void;
  readonly sendReset: (req: RaftResetRequest) => void;
  readonly sendReplay: (req: RaftReplayRequest) => void;
}

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required Raft Chaos DOM element: #${id}`);
  }
  return el as T;
}

/**
 * Parses a required non-empty decimal integer string, returning `NaN` for empty/whitespace
 * inputs so blank form fields never silently coerce to `0`.
 */
export function parseStrictInt(raw: string): number {
  const trimmed = raw.trim();
  if (trimmed === "" || !/^-?\d+$/.test(trimmed)) {
    return Number.NaN;
  }
  return Number(trimmed);
}

function formatEventTag(kind: string): string {
  switch (kind) {
    case "leader_elected":
      return "ELECTED";
    case "election_started":
      return "VOTE";
    case "client_proposed":
      return "PROPOSE";
    case "entry_committed":
      return "COMMIT";
    case "log_rolled_back":
      return "ROLLBACK";
    case "node_killed":
      return "KILL";
    case "node_restarted":
      return "RESTART";
    case "partitioned":
      return "SPLIT";
    case "healed":
      return "HEAL";
    case "fault_config_changed":
      return "FAULTS";
    case "packet_dropped":
      return "DROP";
    case "cluster_reset":
      return "RESET";
    default:
      return kind.toUpperCase();
  }
}

/**
 * Interactive Module 04 (`04 Raft Chaos`) DOM & HiDPI Canvas controller.
 */
export class RaftChaosView {
  private readonly actions: RaftViewActions;
  private latestSnapshot: RaftStateSnapshot | null = null;
  private lastLogMatrixKey = "";
  private lastEventsKey = "";
  private lastReplayKey = "";

  // Telemetry header
  private readonly sourceBadge = requireEl<HTMLElement>("raft-source-badge");
  private readonly statQuorum = requireEl<HTMLElement>("raft-stat-quorum");
  private readonly statLeader = requireEl<HTMLElement>("raft-stat-leader");
  private readonly statClock = requireEl<HTMLElement>("raft-stat-clock");
  private readonly statCommits = requireEl<HTMLElement>("raft-stat-commits");
  private readonly statPackets = requireEl<HTMLElement>("raft-stat-packets");
  private readonly statSeedDigest = requireEl<HTMLElement>("raft-stat-seed-digest");

  // Topology canvas
  private readonly canvasTopology = requireEl<HTMLCanvasElement>("canvas-raft-topology");
  private readonly canvasMeta = requireEl<HTMLElement>("raft-canvas-meta");

  // Primary chaos actions
  private readonly btnKillLeader = requireEl<HTMLButtonElement>("btn-raft-kill-leader");
  private readonly btnPartition = requireEl<HTMLButtonElement>("btn-raft-partition");
  private readonly btnHeal = requireEl<HTMLButtonElement>("btn-raft-heal");
  private readonly btnRestartAll = requireEl<HTMLButtonElement>("btn-raft-restart-all");
  private readonly nodeControlsRow = requireEl<HTMLElement>("raft-node-controls");

  // Network fault form
  private readonly faultForm = requireEl<HTMLFormElement>("raft-fault-form");
  private readonly inputDelay = requireEl<HTMLInputElement>("raft-input-delay");
  private readonly inputDrop = requireEl<HTMLInputElement>("raft-input-drop");
  private readonly btnApplyFaults = requireEl<HTMLButtonElement>("btn-raft-apply-faults");
  private readonly faultPresetButtons: HTMLButtonElement[] = Array.from(
    document.querySelectorAll<HTMLButtonElement>("[data-raft-fault-delay]"),
  );

  // Propose client command form
  private readonly proposeForm = requireEl<HTMLFormElement>("raft-propose-form");
  private readonly inputCommand = requireEl<HTMLInputElement>("raft-input-command");
  private readonly inputTargetNode = requireEl<HTMLSelectElement>("raft-input-target");
  private readonly proposeError = requireEl<HTMLElement>("raft-propose-error");
  private readonly btnPropose = requireEl<HTMLButtonElement>("btn-raft-propose");

  // Reset cluster with seed form
  private readonly resetForm = requireEl<HTMLFormElement>("raft-reset-form");
  private readonly inputResetSeed = requireEl<HTMLInputElement>("raft-reset-seed");
  private readonly btnReset = requireEl<HTMLButtonElement>("btn-raft-reset");

  // Replicated log & event feed
  private readonly logMatrixBody = requireEl<HTMLTableSectionElement>("raft-log-matrix-body");
  private readonly eventsBody = requireEl<HTMLTableSectionElement>("raft-events-body");

  // Private isolated deterministic replay
  private readonly replayForm = requireEl<HTMLFormElement>("raft-replay-form");
  private readonly inputReplaySeed = requireEl<HTMLInputElement>("raft-replay-seed");
  private readonly inputReplayPreset = requireEl<HTMLSelectElement>("raft-replay-preset");
  private readonly inputReplayHorizon = requireEl<HTMLInputElement>("raft-replay-horizon");
  private readonly replayError = requireEl<HTMLElement>("raft-replay-error");
  private readonly btnRunReplay = requireEl<HTMLButtonElement>("btn-raft-run-replay");
  private readonly btnCopyLiveSeed = requireEl<HTMLButtonElement>("btn-raft-copy-seed");
  private readonly replaySummaryBox = requireEl<HTMLElement>("raft-replay-summary");
  private readonly replayTraceBody = requireEl<HTMLTableSectionElement>("raft-replay-trace-body");

  constructor(actions: RaftViewActions) {
    this.actions = actions;
    this.bindEvents();
  }

  public invalidateCanvas(): void {
    if (this.latestSnapshot) {
      drawRaftTopologyCanvas(this.canvasTopology, this.latestSnapshot);
    }
  }

  private bindEvents(): void {
    this.btnKillLeader.addEventListener("click", () => {
      this.actions.sendAction({ action: "kill_leader" });
    });
    this.btnPartition.addEventListener("click", () => {
      this.actions.sendAction({ action: "partition3v2" });
    });
    this.btnHeal.addEventListener("click", () => {
      this.actions.sendAction({ action: "heal_network" });
    });
    this.btnRestartAll.addEventListener("click", () => {
      this.actions.sendAction({ action: "restart_all" });
    });

    this.nodeControlsRow.addEventListener("click", (ev) => {
      const target = (ev.target as HTMLElement | null)?.closest<HTMLButtonElement>(
        "button[data-raft-node]",
      );
      if (!target) {
        return;
      }
      const nodeId = Number(target.dataset.raftNode);
      const alive = target.dataset.raftAlive === "true";
      if (!Number.isSafeInteger(nodeId) || nodeId < 1 || nodeId > 5) {
        return;
      }
      this.actions.sendAction(
        alive ? { action: "kill_node", node_id: nodeId } : { action: "restart_node", node_id: nodeId },
      );
    });

    this.faultForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const delayMs = parseStrictInt(this.inputDelay.value);
      const dropPct = parseStrictInt(this.inputDrop.value);
      const checked = validateRaftChaosAction({
        action: "set_network_faults",
        delay_ms: delayMs,
        drop_rate_pct: dropPct,
      });
      if (!checked.ok) {
        this.proposeError.textContent = checked.error.detail;
        this.proposeError.hidden = false;
        return;
      }
      this.proposeError.hidden = true;
      this.actions.sendAction(checked.value);
    });

    for (const btn of this.faultPresetButtons) {
      btn.addEventListener("click", () => {
        const d = parseStrictInt(btn.dataset.raftFaultDelay ?? "");
        const p = parseStrictInt(btn.dataset.raftFaultDrop ?? "");
        const checked = validateRaftChaosAction({
          action: "set_network_faults",
          delay_ms: d,
          drop_rate_pct: p,
        });
        if (!checked.ok) {
          return;
        }
        this.inputDelay.value = String(d);
        this.inputDrop.value = String(p);
        this.actions.sendAction(checked.value);
      });
    }

    const cmdPresets = document.querySelectorAll<HTMLButtonElement>("[data-raft-cmd]");
    for (const btn of cmdPresets) {
      btn.addEventListener("click", () => {
        const cmd = btn.dataset.raftCmd ?? "";
        if (cmd) {
          this.inputCommand.value = cmd;
          this.proposeError.hidden = true;
        }
      });
    }

    this.proposeForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const rawTarget = this.inputTargetNode.value;
      const targetNode = rawTarget === "auto" ? null : Number(rawTarget);
      const checked = validateRaftChaosAction({
        action: "propose",
        command: this.inputCommand.value,
        target_node: targetNode,
      });
      if (!checked.ok) {
        this.proposeError.textContent = checked.error.detail;
        this.proposeError.hidden = false;
        return;
      }
      this.proposeError.hidden = true;
      this.actions.sendAction(checked.value);
    });

    this.resetForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const seed = parseStrictInt(this.inputResetSeed.value);
      const checked = validateRaftResetRequest({ seed });
      if (!checked.ok) {
        this.proposeError.textContent = checked.error.detail;
        this.proposeError.hidden = false;
        return;
      }
      this.proposeError.hidden = true;
      this.actions.sendReset(checked.value);
    });

    this.btnCopyLiveSeed.addEventListener("click", () => {
      const liveSeed = this.latestSnapshot?.seed ?? RAFT_DEFAULT_SEED;
      this.inputReplaySeed.value = String(liveSeed);
      this.inputResetSeed.value = String(liveSeed);
      if (this.latestSnapshot) {
        const horizon = Math.max(
          RAFT_MIN_REPLAY_HORIZON_MS,
          Math.min(RAFT_MAX_REPLAY_HORIZON_MS, this.latestSnapshot.tick_ms || 3000),
        );
        this.inputReplayHorizon.value = String(horizon);
        if (this.latestSnapshot.tick_ms > RAFT_MAX_REPLAY_HORIZON_MS) {
          this.replayError.textContent = `Live clock (${this.latestSnapshot.tick_ms} ms) exceeds ${RAFT_MAX_REPLAY_HORIZON_MS} ms replay horizon; Reset shared cluster to capture a fresh replayable timeline.`;
          this.replayError.hidden = false;
        } else {
          this.replayError.hidden = true;
        }
      }
    });

    this.replayForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      let seed = parseStrictInt(this.inputReplaySeed.value);
      let horizonMs = parseStrictInt(this.inputReplayHorizon.value);
      const selected = this.inputReplayPreset.value;
      let preset: RaftScenarioPreset;
      let schedule: RaftReplayRequest["schedule"] = [];

      if (selected === "live_history") {
        preset = "custom_schedule";
        const snap = this.latestSnapshot;
        if (snap) {
          seed = snap.seed;
          this.inputReplaySeed.value = String(seed);
          const recorded = snap.recorded_faults;
          const outOfRange = recorded.filter((f) => f.at_ms > horizonMs);
          if (outOfRange.length > 0) {
            if (snap.tick_ms <= RAFT_MAX_REPLAY_HORIZON_MS) {
              horizonMs = Math.max(RAFT_MIN_REPLAY_HORIZON_MS, snap.tick_ms);
              this.inputReplayHorizon.value = String(horizonMs);
            } else {
              this.replayError.textContent = `${outOfRange.length} recorded live fault(s) occurred past the ${RAFT_MAX_REPLAY_HORIZON_MS} ms isolated replay horizon. Reset the live cluster to record a replayable timeline.`;
              this.replayError.hidden = false;
              return;
            }
          }
          schedule = recorded;
        }
      } else {
        preset = selected as RaftScenarioPreset;
      }

      const checked = validateRaftReplayRequest({
        seed,
        preset,
        horizon_ms: horizonMs,
        schedule,
      });
      if (!checked.ok) {
        this.replayError.textContent = checked.error.detail;
        this.replayError.hidden = false;
        return;
      }
      this.replayError.hidden = true;
      this.actions.sendReplay(checked.value);
    });
  }

  public render(state: MissionControlState): void {
    const snap = state.raftSnapshot;
    const connected = state.connection.status === "connected";
    this.latestSnapshot = snap;

    this.sourceBadge.textContent = state.raftIsBaseline ? "BASELINE SEED" : "LIVE 10 Hz";
    this.sourceBadge.className = state.raftIsBaseline
      ? "term-badge term-warn mono"
      : "term-badge term-ok mono";

    const quorumLabel = !snap.quorum_available
      ? `QUORUM LOST (${snap.alive_count}/5)`
      : snap.partition_active
        ? `PARTITIONED 3v2 (${snap.alive_count}/5)`
        : `HEALTHY QUORUM (${snap.alive_count}/5)`;
    this.statQuorum.textContent = quorumLabel;
    this.statLeader.textContent =
      snap.current_leader !== null
        ? `N${snap.current_leader} · Term ${snap.highest_term}`
        : `None · Term ${snap.highest_term}`;
    this.statClock.textContent = `t=${snap.tick_ms} ms · ${snap.elections_started} elec`;
    this.statCommits.textContent = `${snap.committed_count}/64 · ${snap.rollbacks_count} rollbacks`;
    const totalDrops =
      snap.packets_dropped_partition + snap.packets_dropped_fault + snap.packets_dropped_overflow;
    this.statPackets.textContent = `${snap.packets_delivered}/${snap.packets_sent} (${totalDrops} drop)`;
    this.statSeedDigest.textContent = `#${snap.seed} · ${snap.state_digest_hex}`;

    this.canvasMeta.textContent = `in-flight: ${snap.inflight_count} · delay +${snap.delay_ms} ms · drop ${snap.drop_rate_pct}%`;

    // Enable/disable controls based on WS connectivity and live cluster state
    this.btnKillLeader.disabled = !connected || snap.current_leader === null;
    this.btnPartition.disabled = !connected || snap.partition_active;
    this.btnHeal.disabled = !connected || !snap.partition_active;
    this.btnRestartAll.disabled = !connected || snap.alive_count === 5;
    this.btnApplyFaults.disabled = !connected;
    for (const btn of this.faultPresetButtons) {
      btn.disabled = !connected;
    }
    this.btnPropose.disabled = !connected;
    this.btnReset.disabled = !connected;
    this.btnRunReplay.disabled = !connected;

    // Render per-node kill/restart toggles
    const nodeButtons = this.nodeControlsRow.querySelectorAll<HTMLButtonElement>(
      "button[data-raft-node]",
    );
    for (const btn of nodeButtons) {
      const id = Number(btn.dataset.raftNode);
      const node = snap.nodes.find((n) => n.node_id === id);
      if (!node) continue;
      btn.disabled = !connected;
      btn.dataset.raftAlive = String(node.alive);
      btn.textContent = node.alive
        ? `Kill N${id} (${node.role.slice(0, 1).toUpperCase()})`
        : `Restart N${id}`;
      btn.className = node.alive ? "btn btn-ghost btn-xs" : "btn btn-secondary btn-xs";
    }

    drawRaftTopologyCanvas(this.canvasTopology, snap);
    this.renderLogMatrix(snap);
    this.renderEvents(snap);
    this.renderReplayResult(state);
  }

  private renderLogMatrix(snap: RaftStateSnapshot): void {
    const key = snap.nodes
      .map(
        (n) =>
          `${n.node_id}:${n.alive ? 1 : 0}:${n.role}:${n.term}:${n.partition_group}:${n.commit_index}:${n.log.map((e) => `${e.term}:${e.command}`).join(",")}`,
      )
      .join("|");
    if (key === this.lastLogMatrixKey) {
      return;
    }
    this.lastLogMatrixKey = key;

    const frag = document.createDocumentFragment();
    for (const node of snap.nodes) {
      const tr = document.createElement("tr");
      if (!node.alive) {
        tr.className = "raft-row-dead";
      } else if (node.role === "leader") {
        tr.className = "raft-row-leader";
      }

      const tdId = document.createElement("td");
      tdId.className = "mono";
      tdId.textContent = `N${node.node_id}`;

      const tdRole = document.createElement("td");
      const badge = document.createElement("span");
      badge.className = !node.alive
        ? "term-badge term-err mono"
        : node.role === "leader"
          ? "term-badge term-ok mono"
          : node.role === "candidate"
            ? "term-badge term-warn mono"
            : "term-badge mono";
      badge.textContent = !node.alive ? "DEAD" : node.role.toUpperCase();
      tdRole.appendChild(badge);

      const tdTerm = document.createElement("td");
      tdTerm.className = "mono";
      tdTerm.textContent = `T${node.term} · g${node.partition_group}`;

      const tdCommit = document.createElement("td");
      tdCommit.className = "mono";
      tdCommit.textContent = `${node.commit_index} / ${node.last_log_index}`;

      const tdLog = document.createElement("td");
      tdLog.className = "raft-log-strip mono";
      if (node.log.length === 0) {
        const empty = document.createElement("span");
        empty.className = "muted";
        empty.textContent = "(empty log)";
        tdLog.appendChild(empty);
      } else {
        const visible = node.log.slice(-10);
        if (node.log.length > 10) {
          const prefix = document.createElement("span");
          prefix.className = "muted";
          prefix.textContent = `…+${node.log.length - 10} `;
          tdLog.appendChild(prefix);
        }
        for (const entry of visible) {
          const chip = document.createElement("span");
          const committed = entry.index <= node.commit_index;
          chip.className = committed
            ? "raft-entry-chip raft-entry-committed"
            : "raft-entry-chip raft-entry-uncommitted";
          chip.textContent = `#${entry.index}[T${entry.term}] ${entry.command}`;
          tdLog.appendChild(chip);
        }
      }

      tr.append(tdId, tdRole, tdTerm, tdCommit, tdLog);
      frag.appendChild(tr);
    }

    this.logMatrixBody.replaceChildren(frag);
  }

  private renderEvents(snap: RaftStateSnapshot): void {
    const latestSeq = snap.recent_events[snap.recent_events.length - 1]?.seq ?? 0;
    const key = `${snap.seed}:${snap.tick_ms}:${snap.state_digest_hex}:${latestSeq}:${snap.recent_events.length}`;
    if (key === this.lastEventsKey) {
      return;
    }
    this.lastEventsKey = key;

    const frag = document.createDocumentFragment();
    const recent = [...snap.recent_events].reverse().slice(0, 16);
    if (recent.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 4;
      td.className = "table-empty";
      td.textContent = "No consensus events recorded yet.";
      tr.appendChild(td);
      frag.appendChild(tr);
    } else {
      for (const ev of recent) {
        const tr = document.createElement("tr");
        const tdTime = document.createElement("td");
        tdTime.textContent = `${ev.at_ms}ms`;
        const tdTerm = document.createElement("td");
        tdTerm.textContent = `T${ev.term}`;
        const tdKind = document.createElement("td");
        const pill = document.createElement("span");
        pill.className =
          ev.kind === "log_rolled_back" || ev.kind === "node_killed" || ev.kind === "partitioned"
            ? "term-badge term-err mono"
            : ev.kind === "leader_elected" || ev.kind === "entry_committed" || ev.kind === "healed"
              ? "term-badge term-ok mono"
              : "term-badge term-warn mono";
        pill.textContent = formatEventTag(ev.kind);
        tdKind.appendChild(pill);
        const tdSummary = document.createElement("td");
        tdSummary.textContent = ev.summary;
        tr.append(tdTime, tdTerm, tdKind, tdSummary);
        frag.appendChild(tr);
      }
    }
    this.eventsBody.replaceChildren(frag);
  }

  private renderReplayResult(state: MissionControlState): void {
    const out = state.raftLastReplay;
    const key = out ? `${out.seed}:${out.preset}:${out.horizon_ms}:${out.state_digest_hex}:${out.elapsed_us}` : "none";
    if (key === this.lastReplayKey) {
      return;
    }
    this.lastReplayKey = key;

    if (!out) {
      return;
    }

    const fragSummary = document.createDocumentFragment();
    const head = document.createElement("div");
    head.className = "wal-lookup-head";
    const badge = document.createElement("span");
    badge.className = out.safety_verified ? "term-badge term-ok mono" : "term-badge term-err mono";
    badge.textContent = out.safety_verified
      ? "SAFETY INVARIANTS VERIFIED"
      : "SAFETY VIOLATION";
    const digest = document.createElement("span");
    digest.className = "mono";
    digest.textContent = `digest: ${out.state_digest_hex} · ${out.elapsed_us} us`;
    head.append(badge, digest);

    const detail = document.createElement("div");
    detail.className = "wal-fault-summary mono";
    detail.textContent = `seed=${out.seed} · preset=${out.preset} · ${out.horizon_ms}ms virtual · leader=${out.final_leader !== null ? `N${out.final_leader}` : "none"} (T${out.final_term}) · commits=${out.committed_count} · rollbacks=${out.rollbacks_count} · elections=${out.elections_started} · pkts=${out.packets_delivered}/${out.packets_sent} (${out.packets_dropped} drop)`;
    fragSummary.append(head, detail);
    this.replaySummaryBox.replaceChildren(fragSummary);

    const fragRows = document.createDocumentFragment();
    if (out.trace.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 4;
      td.className = "table-empty";
      td.textContent = "Replay finished with zero emitted trace events.";
      tr.appendChild(td);
      fragRows.appendChild(tr);
    } else {
      for (const ev of out.trace) {
        const tr = document.createElement("tr");
        const tdAt = document.createElement("td");
        tdAt.textContent = `${ev.at_ms}ms`;
        const tdTerm = document.createElement("td");
        tdTerm.textContent = `T${ev.term}`;
        const tdKind = document.createElement("td");
        tdKind.textContent = formatEventTag(ev.kind);
        const tdMsg = document.createElement("td");
        tdMsg.textContent = ev.summary;
        tr.append(tdAt, tdTerm, tdKind, tdMsg);
        fragRows.appendChild(tr);
      }
    }
    this.replayTraceBody.replaceChildren(fragRows);
  }
}
