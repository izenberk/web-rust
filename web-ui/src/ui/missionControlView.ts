import type { LoadBenchmarkMode } from "../generated/protocol/LoadBenchmarkMode";
import type { LoadJobRequest } from "../generated/protocol/LoadJobRequest";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import type { RaftChaosAction } from "../generated/protocol/RaftChaosAction";
import type { RaftReplayRequest } from "../generated/protocol/RaftReplayRequest";
import type { RaftResetRequest } from "../generated/protocol/RaftResetRequest";
import type { SympathyJobRequest } from "../generated/protocol/SympathyJobRequest";
import type { WalAppendRequest } from "../generated/protocol/WalAppendRequest";
import type { WalFaultSimRequest } from "../generated/protocol/WalFaultSimRequest";
import type { WalLookupRequest } from "../generated/protocol/WalLookupRequest";
import {
  drawAbComparisonChart,
  drawLatencyTrend,
  drawSparkline,
} from "../charts/canvasCharts";
import {
  formatBytes,
  formatCount,
  formatLatencyUs,
  formatModeLabel,
  formatModeShort,
  formatOpsPerSec,
  formatRatio,
  formatSignedBytes,
  formatTraceTsUs,
  formatUptimeMs,
} from "../charts/scale";
import { validateLoadJobRequest } from "../protocol/codec";
import {
  TRACE_BUFFER_CAP,
  computeAbComparison,
  deriveQueueBanner,
  resolveAbRuns,
  type LoadRunEntry,
  type MissionControlState,
  type StoreEvent,
  type TraceFilterLevel,
} from "../state/store";
import { RaftChaosView } from "./raftView";
import { SympathyLabView } from "./sympathyView";
import { BinaryWalView } from "./walView";

export interface ViewActions {
  readonly dispatch: (event: StoreEvent) => void;
  readonly submitJob: (req: LoadJobRequest) => void;
  readonly submitSympathyJob: (req: SympathyJobRequest) => void;
  readonly walAppend: (req: WalAppendRequest) => void;
  readonly walLookup: (req: WalLookupRequest) => void;
  readonly walInspectFrame: (seq: number) => void;
  readonly walSimulateFault: (req: WalFaultSimRequest) => void;
  readonly raftAction: (action: RaftChaosAction) => void;
  readonly raftReset: (req: RaftResetRequest) => void;
  readonly raftReplay: (req: RaftReplayRequest) => void;
  readonly cancelJob: (jobId: number) => void;
  readonly reconnect: () => void;
}

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required Systems Lab DOM element: #${id}`);
  }
  return el as T;
}

function terminationBadgeMeta(reason: LoadRunSummary["terminated_reason"]): {
  readonly label: string;
  readonly cls: string;
} {
  switch (reason) {
    case "completed":
      return { label: "OK", cls: "term-badge term-ok mono" };
    case "timeout_clamped":
      return { label: "TIMEOUT-CLAMPED", cls: "term-badge term-warn mono" };
    case "cancelled":
      return { label: "CANCELLED", cls: "term-badge term-err mono" };
  }
}

/**
 * Redesigned Systems Lab DOM & HiDPI Canvas view (isolated strictly to `/lab`).
 * Zero `/arlog`, `/docs`, or old overview duplication.
 */
export class MissionControlView {
  private readonly actions: ViewActions;
  private latestState: MissionControlState | null = null;
  private rafScheduled = false;

  // HUD elements
  private readonly hudHeap = requireEl<HTMLElement>("hud-heap");
  private readonly hudRss = requireEl<HTMLElement>("hud-rss");
  private readonly hudAllocRate = requireEl<HTMLElement>("hud-alloc-rate");
  private readonly hudTasks = requireEl<HTMLElement>("hud-tasks");
  private readonly hudPeers = requireEl<HTMLElement>("hud-peers");
  private readonly hudUptime = requireEl<HTMLElement>("hud-uptime");
  private readonly hudRtt = requireEl<HTMLElement>("hud-rtt");
  private readonly hudConnBadge = requireEl<HTMLElement>("hud-conn-badge");
  private readonly canvasHudHeap = requireEl<HTMLCanvasElement>("canvas-hud-heap");
  private readonly canvasHudAlloc = requireEl<HTMLCanvasElement>("canvas-hud-alloc");
  private readonly btnReconnect = requireEl<HTMLButtonElement>("btn-reconnect");

  // Stage & module tabs
  private readonly stageMain = requireEl<HTMLElement>("stage-main");
  private readonly tabLoadArena = requireEl<HTMLButtonElement>("mod-load-arena");
  private readonly tabSympathyLab = requireEl<HTMLButtonElement>("mod-sympathy-lab");
  private readonly tabBinaryWal = requireEl<HTMLButtonElement>("mod-binary-wal");
  private readonly tabRaftChaos = requireEl<HTMLButtonElement>("mod-raft-chaos");
  private readonly panelLoadArena = requireEl<HTMLElement>("panel-load-arena");
  private readonly panelSympathyLab = requireEl<HTMLElement>("panel-sympathy-lab");
  private readonly panelBinaryWal = requireEl<HTMLElement>("panel-binary-wal");
  private readonly panelRaftChaos = requireEl<HTMLElement>("panel-raft-chaos");
  private readonly navSeqMeta = requireEl<HTMLElement>("nav-seq-meta");
  private readonly globalNotice = requireEl<HTMLElement>("global-notice");
  private readonly sympathyView: SympathyLabView;
  private readonly walView: BinaryWalView;
  private readonly raftView: RaftChaosView;

  // Queue & form
  private readonly queueBanner = requireEl<HTMLElement>("queue-banner");
  private readonly queueHeadline = requireEl<HTMLElement>("queue-headline");
  private readonly queueDetail = requireEl<HTMLElement>("queue-detail");
  private readonly btnCancelJob = requireEl<HTMLButtonElement>("btn-cancel-job");
  private readonly loadJobForm = requireEl<HTMLFormElement>("load-job-form");
  private readonly inputMode = requireEl<HTMLSelectElement>("input-mode");
  private readonly inputConcurrency = requireEl<HTMLInputElement>("input-concurrency");
  private readonly inputDuration = requireEl<HTMLInputElement>("input-duration");
  private readonly inputPayload = requireEl<HTMLInputElement>("input-payload");
  private readonly formError = requireEl<HTMLElement>("form-error");
  private readonly btnSubmitJob = requireEl<HTMLButtonElement>("btn-submit-job");

  // Live latency panel
  private readonly liveChartTitle = requireEl<HTMLElement>("live-chart-title");
  private readonly liveOpsSec = requireEl<HTMLElement>("live-ops-sec");
  private readonly liveTotalOps = requireEl<HTMLElement>("live-total-ops");
  private readonly liveP50 = requireEl<HTMLElement>("live-p50");
  private readonly liveP95 = requireEl<HTMLElement>("live-p95");
  private readonly liveP99 = requireEl<HTMLElement>("live-p99");
  private readonly liveP999 = requireEl<HTMLElement>("live-p999");
  private readonly liveMax = requireEl<HTMLElement>("live-max");
  private readonly canvasLatencyTrend = requireEl<HTMLCanvasElement>("canvas-latency-trend");

  // A/B comparison & history
  private readonly btnClearA = requireEl<HTMLButtonElement>("btn-clear-a");
  private readonly btnClearB = requireEl<HTMLButtonElement>("btn-clear-b");
  private readonly slotATitle = requireEl<HTMLElement>("slot-a-title");
  private readonly slotAMetrics = requireEl<HTMLElement>("slot-a-metrics");
  private readonly slotABadge = requireEl<HTMLElement>("slot-a-badge");
  private readonly slotBTitle = requireEl<HTMLElement>("slot-b-title");
  private readonly slotBMetrics = requireEl<HTMLElement>("slot-b-metrics");
  private readonly slotBBadge = requireEl<HTMLElement>("slot-b-badge");
  private readonly deltaHeadline = requireEl<HTMLElement>("delta-headline");
  private readonly deltaMetrics = requireEl<HTMLElement>("delta-metrics");
  private readonly canvasAbCompare = requireEl<HTMLCanvasElement>("canvas-ab-compare");
  private readonly runHistoryBody = requireEl<HTMLTableSectionElement>("run-history-body");

  // Trace drawer
  private readonly traceDrawer = requireEl<HTMLElement>("trace-drawer");
  private readonly btnToggleDrawer = requireEl<HTMLButtonElement>("btn-toggle-drawer");
  private readonly traceCount = requireEl<HTMLElement>("trace-count");
  private readonly tracePausedBadge = requireEl<HTMLElement>("trace-paused-badge");
  private readonly btnTracePause = requireEl<HTMLButtonElement>("btn-trace-pause");
  private readonly btnTraceClear = requireEl<HTMLButtonElement>("btn-trace-clear");
  private readonly traceBody = requireEl<HTMLElement>("trace-body");

  private lastRenderedRunHistoryKey = "";
  private lastRenderedTraceKey = "";
  private resizeObserver: ResizeObserver | null = null;

  constructor(actions: ViewActions) {
    this.actions = actions;
    this.sympathyView = new SympathyLabView(actions.submitSympathyJob);
    this.walView = new BinaryWalView({
      append: actions.walAppend,
      lookup: actions.walLookup,
      inspectFrame: actions.walInspectFrame,
      simulateFault: actions.walSimulateFault,
    });
    this.raftView = new RaftChaosView({
      sendAction: actions.raftAction,
      sendReset: actions.raftReset,
      sendReplay: actions.raftReplay,
    });
    this.bindEvents();
  }

  dispose(): void {
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
  }

  /**
   * Pre-fills the Load Arena control inputs from a validated URL preset deep-link.
   */
  public applyPreset(req: LoadJobRequest): void {
    this.inputMode.value = req.mode;
    this.inputConcurrency.value = String(req.concurrency);
    this.inputDuration.value = String(req.duration_ms);
    this.inputPayload.value = String(req.payload_bytes);
    this.formError.hidden = true;
  }

  public applySympathyPreset(req: SympathyJobRequest): void {
    this.sympathyView.applyPreset(req);
  }

  scheduleRender(state: MissionControlState): void {
    this.latestState = state;
    if (this.rafScheduled) {
      return;
    }
    this.rafScheduled = true;
    window.requestAnimationFrame(() => {
      this.rafScheduled = false;
      if (this.latestState) {
        this.renderNow(this.latestState);
      }
    });
  }

  private bindEvents(): void {
    this.btnReconnect.addEventListener("click", () => this.actions.reconnect());

    const syncTabUrl = (tabParam: string | null): void => {
      if (typeof window === "undefined" || !window.history?.replaceState) {
        return;
      }
      const nextUrl = tabParam ? `/lab?tab=${tabParam}` : "/lab";
      try {
        window.history.replaceState(null, "", nextUrl);
      } catch {
        // Ignore restricted history environments
      }
    };

    const selectLoadTab = (): void => {
      syncTabUrl(null);
      this.actions.dispatch({ type: "select_tab", tab: "load_arena" });
    };
    const selectSympathyTab = (): void => {
      syncTabUrl("sympathy");
      this.sympathyView.invalidateCanvases();
      this.actions.dispatch({ type: "select_tab", tab: "sympathy_lab" });
    };
    const selectWalTab = (): void => {
      syncTabUrl("wal");
      this.actions.dispatch({ type: "select_tab", tab: "binary_wal" });
    };
    const selectRaftTab = (): void => {
      syncTabUrl("raft");
      this.raftView.invalidateCanvas();
      this.actions.dispatch({ type: "select_tab", tab: "raft_chaos" });
    };
    this.tabLoadArena.addEventListener("click", selectLoadTab);
    this.tabSympathyLab.addEventListener("click", selectSympathyTab);
    this.tabBinaryWal.addEventListener("click", selectWalTab);
    this.tabRaftChaos.addEventListener("click", selectRaftTab);

    // Accessible ARIA tablist ArrowLeft / ArrowRight keyboard navigation across all 4 live tabs
    const orderedTabs: readonly { el: HTMLButtonElement; select: () => void }[] = [
      { el: this.tabLoadArena, select: selectLoadTab },
      { el: this.tabSympathyLab, select: selectSympathyTab },
      { el: this.tabBinaryWal, select: selectWalTab },
      { el: this.tabRaftChaos, select: selectRaftTab },
    ];
    const handleTabKeyDown = (ev: KeyboardEvent): void => {
      if (ev.key === "ArrowRight" || ev.key === "ArrowLeft") {
        ev.preventDefault();
        const curIdx = orderedTabs.findIndex((t) => t.el === document.activeElement);
        const step = ev.key === "ArrowRight" ? 1 : -1;
        const nextIdx = (curIdx + step + orderedTabs.length) % orderedTabs.length;
        const next = orderedTabs[nextIdx];
        if (next) {
          next.el.focus();
          next.select();
        }
      }
    };
    this.tabLoadArena.addEventListener("keydown", handleTabKeyDown);
    this.tabSympathyLab.addEventListener("keydown", handleTabKeyDown);
    this.tabBinaryWal.addEventListener("keydown", handleTabKeyDown);
    this.tabRaftChaos.addEventListener("keydown", handleTabKeyDown);

    this.btnCancelJob.addEventListener("click", () => {
      const q = this.latestState?.queueStatus;
      if (q && q.your_job_id !== null && q.your_position !== null && q.your_position > 0) {
        this.actions.cancelJob(q.your_job_id);
      }
    });

    this.loadJobForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const req: LoadJobRequest = {
        mode: this.inputMode.value as LoadBenchmarkMode,
        concurrency: Number(this.inputConcurrency.value),
        duration_ms: Number(this.inputDuration.value),
        payload_bytes: Number(this.inputPayload.value),
      };
      const checked = validateLoadJobRequest(req);
      if (!checked.ok) {
        this.formError.textContent = checked.error.detail;
        this.formError.hidden = false;
        return;
      }
      this.formError.hidden = true;
      this.actions.submitJob(checked.value);
    });

    const presetButtons = document.querySelectorAll<HTMLButtonElement>("[data-preset]");
    const clearPresetActive = (): void => {
      for (const b of presetButtons) {
        b.classList.remove("btn-preset-active");
        b.setAttribute("aria-pressed", "false");
      }
    };
    for (const field of [
      this.inputMode,
      this.inputConcurrency,
      this.inputDuration,
      this.inputPayload,
    ]) {
      field.addEventListener("input", clearPresetActive);
    }

    for (const btn of presetButtons) {
      btn.setAttribute("aria-pressed", "false");
      btn.addEventListener("click", () => {
        const preset = btn.dataset.preset;
        if (preset === "mutex") {
          this.inputMode.value = "contention_mutex";
          this.inputConcurrency.value = "32";
          this.inputDuration.value = "2500";
          this.inputPayload.value = "256";
        } else if (preset === "lockfree") {
          this.inputMode.value = "contention_lock_free";
          this.inputConcurrency.value = "32";
          this.inputDuration.value = "2500";
          this.inputPayload.value = "256";
        } else if (preset === "json") {
          this.inputMode.value = "serialization_json";
          this.inputConcurrency.value = "8";
          this.inputDuration.value = "2500";
          this.inputPayload.value = "2048";
        } else if (preset === "rkyv") {
          this.inputMode.value = "serialization_rkyv";
          this.inputConcurrency.value = "8";
          this.inputDuration.value = "2500";
          this.inputPayload.value = "2048";
        }
        clearPresetActive();
        btn.classList.add("btn-preset-active");
        btn.setAttribute("aria-pressed", "true");
        this.formError.hidden = true;
      });
    }

    this.btnClearA.addEventListener("click", () => {
      this.actions.dispatch({ type: "clear_ab_slot", slot: "A" });
    });
    this.btnClearB.addEventListener("click", () => {
      this.actions.dispatch({ type: "clear_ab_slot", slot: "B" });
    });

    this.btnToggleDrawer.addEventListener("click", () => {
      this.actions.dispatch({ type: "toggle_trace_drawer" });
    });
    this.btnTracePause.addEventListener("click", () => {
      this.actions.dispatch({ type: "toggle_trace_pause" });
    });
    this.btnTraceClear.addEventListener("click", () => {
      this.actions.dispatch({ type: "clear_traces" });
    });

    const filterBtns = document.querySelectorAll<HTMLButtonElement>("[data-trace-filter]");
    for (const btn of filterBtns) {
      btn.addEventListener("click", () => {
        const level = (btn.dataset.traceFilter ?? "all") as TraceFilterLevel;
        this.actions.dispatch({ type: "set_trace_filter", level });
      });
    }

    const handleViewportResize = (): void => {
      this.sympathyView.invalidateCanvases();
      this.raftView.invalidateCanvas();
      if (this.latestState) {
        this.scheduleRender(this.latestState);
      }
    };

    window.addEventListener("resize", handleViewportResize);
    window.addEventListener("orientationchange", handleViewportResize);

    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.sympathyView.invalidateCanvases();
        this.raftView.invalidateCanvas();
        if (this.latestState) {
          this.scheduleRender(this.latestState);
        }
      });
      this.resizeObserver.observe(this.stageMain);
    }
  }

  private renderNow(state: MissionControlState): void {
    this.renderHud(state);
    this.renderNotice(state);
    this.renderActiveTab(state);
    this.renderLoadArena(state);
    if (state.activeTab === "sympathy_lab") {
      this.sympathyView.render(state);
    } else if (state.activeTab === "binary_wal") {
      this.walView.render(state);
    } else if (state.activeTab === "raft_chaos") {
      this.raftView.render(state);
    }
    this.renderTraceDrawer(state);
  }

  private renderActiveTab(state: MissionControlState): void {
    const isSympathy = state.activeTab === "sympathy_lab";
    const isWal = state.activeTab === "binary_wal";
    const isRaft = state.activeTab === "raft_chaos";
    const isLoad = !isSympathy && !isWal && !isRaft;
    this.tabLoadArena.setAttribute("aria-selected", String(isLoad));
    this.tabSympathyLab.setAttribute("aria-selected", String(isSympathy));
    this.tabBinaryWal.setAttribute("aria-selected", String(isWal));
    this.tabRaftChaos.setAttribute("aria-selected", String(isRaft));
    this.panelLoadArena.hidden = !isLoad;
    this.panelSympathyLab.hidden = !isSympathy;
    this.panelBinaryWal.hidden = !isWal;
    this.panelRaftChaos.hidden = !isRaft;

    // Show the shared CPU benchmark queue banner on Load Arena & Sympathy Lab,
    // or whenever a CPU benchmark is actively running/queued on any tab.
    const queueBusy =
      state.queueStatus !== null &&
      (state.queueStatus.active_job_id !== null || state.queueStatus.queued_count > 0);
    this.queueBanner.hidden = (isWal || isRaft) && !queueBusy;
  }

  private renderHud(state: MissionControlState): void {
    const t = state.latestTelemetry;
    this.hudHeap.textContent = t ? formatBytes(t.heap_in_use_bytes) : "--";
    this.hudRss.textContent = t ? (t.rss_bytes !== null ? formatBytes(t.rss_bytes) : "N/A") : "--";
    this.hudAllocRate.textContent = t
      ? `${formatOpsPerSec(t.alloc_ops_per_sec)} / ${formatOpsPerSec(t.dealloc_ops_per_sec)}`
      : "--";
    this.hudTasks.textContent = t ? String(t.active_workload_tasks) : "0";
    this.hudPeers.textContent = t ? String(t.connected_peers) : "0";
    this.hudUptime.textContent = t ? formatUptimeMs(t.uptime_ms) : "00:00:00";
    this.hudRtt.textContent = state.wsRttMs !== null ? `${state.wsRttMs} ms` : "--";

    switch (state.connection.status) {
      case "connected":
        this.hudConnBadge.textContent = "LIVE";
        this.hudConnBadge.className = "conn-badge conn-connected mono";
        break;
      case "connecting":
        this.hudConnBadge.textContent =
          state.connection.attempt > 0
            ? `CONNECTING (#${state.connection.attempt})`
            : "CONNECTING";
        this.hudConnBadge.className = "conn-badge conn-connecting mono";
        break;
      case "disconnected":
        this.hudConnBadge.textContent = `RETRY ${(state.connection.retryInMs / 1000).toFixed(1)}s`;
        this.hudConnBadge.className = "conn-badge conn-disconnected mono";
        break;
    }

    const hist = state.telemetryHistory.toArray();
    drawSparkline(
      this.canvasHudHeap,
      hist.map((s) => s.heap_in_use_bytes),
      "#10b981",
      "rgba(16, 185, 129, 0.16)",
    );
    drawSparkline(
      this.canvasHudAlloc,
      hist.map((s) => s.alloc_ops_per_sec),
      "#c5a880",
      "rgba(197, 168, 128, 0.18)",
    );

    this.navSeqMeta.textContent = `seq: ${state.lastSeq ?? "--"} · gaps: ${state.seqGapCount}`;
  }

  private renderNotice(state: MissionControlState): void {
    if (!state.notice) {
      this.globalNotice.hidden = true;
      return;
    }
    this.globalNotice.hidden = false;
    this.globalNotice.textContent = state.notice.text;
    this.globalNotice.className = `notice-bar notice-${state.notice.kind}`;
  }

  private renderLoadArena(state: MissionControlState): void {
    const banner = deriveQueueBanner(state.queueStatus);
    this.queueHeadline.textContent = banner.headline;
    this.queueDetail.textContent = banner.detail;
    this.queueBanner.className = `queue-banner queue-${banner.kind.replace("_", "-")}`;

    const canCancel =
      state.connection.status === "connected" &&
      state.queueStatus !== null &&
      state.queueStatus.your_job_id !== null &&
      state.queueStatus.your_position !== null &&
      state.queueStatus.your_position > 0;
    this.btnCancelJob.hidden = !canCancel;

    const alreadyHasJob = state.queueStatus !== null && state.queueStatus.your_job_id !== null;
    this.btnSubmitJob.disabled = state.connection.status !== "connected" || alreadyHasJob;
    if (state.connection.status !== "connected") {
      this.btnSubmitJob.textContent = "Connecting to Lab...";
    } else if (alreadyHasJob) {
      this.btnSubmitJob.textContent =
        state.queueStatus?.your_position && state.queueStatus.your_position > 0
          ? `Queued (#${state.queueStatus.your_position})...`
          : "Benchmark Running...";
    } else {
      this.btnSubmitJob.textContent = "Run Load Benchmark \u2192";
    }

    const ticks = state.progressHistory.toArray();
    const latestTick = ticks.length > 0 ? ticks[ticks.length - 1] : null;
    if (latestTick) {
      this.liveChartTitle.textContent = `Live Tail Latency · Job #${latestTick.job_id} (${formatModeShort(latestTick.mode)})`;
      this.liveOpsSec.textContent = formatOpsPerSec(latestTick.ops_per_sec);
      this.liveTotalOps.textContent = formatCount(latestTick.total_ops);
      this.liveP50.textContent = formatLatencyUs(latestTick.latency.p50_us);
      this.liveP95.textContent = formatLatencyUs(latestTick.latency.p95_us);
      this.liveP99.textContent = formatLatencyUs(latestTick.latency.p99_us);
      this.liveP999.textContent = formatLatencyUs(latestTick.latency.p999_us);
      this.liveMax.textContent = formatLatencyUs(latestTick.latency.max_us);
    } else {
      this.liveChartTitle.textContent = "Live Tail Latency Stream";
      this.liveOpsSec.textContent = "--";
      this.liveTotalOps.textContent = "--";
      this.liveP50.textContent = "--";
      this.liveP95.textContent = "--";
      this.liveP99.textContent = "--";
      this.liveP999.textContent = "--";
      this.liveMax.textContent = "--";
    }

    drawLatencyTrend(this.canvasLatencyTrend, ticks);

    const { slotA, slotB } = resolveAbRuns(state);
    this.renderAbSlot(state.slotA, this.slotATitle, this.slotAMetrics, this.slotABadge, "A");
    this.renderAbSlot(state.slotB, this.slotBTitle, this.slotBMetrics, this.slotBBadge, "B");

    const comparison = computeAbComparison(slotA, slotB);
    if (comparison) {
      this.deltaHeadline.textContent = `Throughput: ${formatRatio(comparison.throughputRatio, false)} · p99: ${formatRatio(comparison.p99Ratio, true)} · p99.9: ${formatRatio(comparison.p999Ratio, true)}`;
      this.deltaMetrics.textContent = `p50 ${formatRatio(comparison.p50Ratio, true)} · p95 ${formatRatio(comparison.p95Ratio, true)} · max ${formatRatio(comparison.maxRatio, true)} · alloc Δ ${formatSignedBytes(comparison.allocBytesDeltaDiff)}`;
    } else {
      this.deltaHeadline.textContent = "Ready to compare";
      this.deltaMetrics.textContent =
        "Run a candidate benchmark above (or pin any two runs) to compute speedup & tail latency ratios.";
    }

    drawAbComparisonChart(this.canvasAbCompare, slotA, slotB);
    this.renderRunHistory(
      state.runHistory.toArray(),
      state.slotA?.runKey ?? null,
      state.slotB?.runKey ?? null,
    );
  }

  private renderAbSlot(
    entry: LoadRunEntry | null,
    titleEl: HTMLElement,
    metricsEl: HTMLElement,
    badgeEl: HTMLElement,
    slotName: "A" | "B",
  ): void {
    if (!entry) {
      titleEl.textContent = slotName === "A" ? "No baseline pinned" : "No candidate pinned yet";
      metricsEl.textContent =
        slotName === "A"
          ? "Run a benchmark or click Pin A below."
          : "Your next completed run auto-pins to Slot B (or click Pin B below).";
      badgeEl.hidden = true;
      return;
    }

    const run = entry.summary;
    const isBaseline = entry.runKey === 0 && run.job_id === 0;
    titleEl.textContent = isBaseline
      ? `Baseline · ${formatModeLabel(run.mode)}`
      : `Job #${run.job_id} · ${formatModeLabel(run.mode)}`;
    metricsEl.textContent = `${formatOpsPerSec(run.ops_per_sec)} ops/s · p50 ${formatLatencyUs(run.latency.p50_us)} · p95 ${formatLatencyUs(run.latency.p95_us)} · p99 ${formatLatencyUs(run.latency.p99_us)} · p99.9 ${formatLatencyUs(run.latency.p999_us)} · alloc ${formatSignedBytes(run.alloc_bytes_delta)}`;
    if (isBaseline) {
      badgeEl.textContent = "VPS BASELINE";
      badgeEl.className = "term-badge term-ok mono";
      badgeEl.hidden = false;
    } else {
      const badge = terminationBadgeMeta(run.terminated_reason);
      badgeEl.textContent = badge.label;
      badgeEl.className = badge.cls;
      badgeEl.hidden = false;
    }
  }

  private renderRunHistory(
    runs: readonly LoadRunEntry[],
    slotAKey: number | null,
    slotBKey: number | null,
  ): void {
    const cacheKey = `${runs.length}:${runs[runs.length - 1]?.runKey ?? 0}:${slotAKey ?? ""}:${slotBKey ?? ""}`;
    if (cacheKey === this.lastRenderedRunHistoryKey) {
      return;
    }
    this.lastRenderedRunHistoryKey = cacheKey;

    this.runHistoryBody.replaceChildren();
    if (runs.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 11;
      td.className = "muted empty-cell";
      td.textContent = "No live runs recorded in this session yet — submit a benchmark above.";
      tr.appendChild(td);
      this.runHistoryBody.appendChild(tr);
      return;
    }

    const fragment = document.createDocumentFragment();
    for (let i = runs.length - 1; i >= 0; i -= 1) {
      const entry = runs[i];
      if (!entry) continue;
      const run = entry.summary;
      const tr = document.createElement("tr");

      const appendCell = (text: string, cls?: string): void => {
        const td = document.createElement("td");
        td.textContent = text;
        if (cls) td.className = cls;
        tr.appendChild(td);
      };

      appendCell(`#${run.job_id}`);
      appendCell(formatModeShort(run.mode));

      const statusTd = document.createElement("td");
      const badge = terminationBadgeMeta(run.terminated_reason);
      const pill = document.createElement("span");
      pill.className = badge.cls;
      pill.textContent = badge.label;
      statusTd.appendChild(pill);
      tr.appendChild(statusTd);

      appendCell(`${run.elapsed_ms} ms`);
      appendCell(formatOpsPerSec(run.ops_per_sec));
      appendCell(formatLatencyUs(run.latency.p50_us), "val-p50");
      appendCell(formatLatencyUs(run.latency.p95_us), "val-p95");
      appendCell(formatLatencyUs(run.latency.p99_us), "val-p99");
      appendCell(formatLatencyUs(run.latency.p999_us), "val-p999");
      appendCell(formatSignedBytes(run.alloc_bytes_delta));

      const actionTd = document.createElement("td");
      actionTd.className = "pin-cell";

      const btnA = document.createElement("button");
      btnA.type = "button";
      const isPinnedA = entry.runKey === slotAKey;
      btnA.className = isPinnedA ? "btn btn-xs btn-pin-active" : "btn btn-ghost btn-xs";
      btnA.textContent = isPinnedA ? "Pinned A" : "Pin A";
      btnA.setAttribute("aria-pressed", String(isPinnedA));
      btnA.setAttribute("aria-label", `${isPinnedA ? "Pinned" : "Pin"} Job #${run.job_id} to Slot A`);
      btnA.addEventListener("click", () => {
        this.actions.dispatch({ type: "pin_ab_slot", slot: "A", runKey: entry.runKey });
      });

      const btnB = document.createElement("button");
      btnB.type = "button";
      const isPinnedB = entry.runKey === slotBKey;
      btnB.className = isPinnedB ? "btn btn-xs btn-pin-active" : "btn btn-ghost btn-xs";
      btnB.textContent = isPinnedB ? "Pinned B" : "Pin B";
      btnB.setAttribute("aria-pressed", String(isPinnedB));
      btnB.setAttribute("aria-label", `${isPinnedB ? "Pinned" : "Pin"} Job #${run.job_id} to Slot B`);
      btnB.addEventListener("click", () => {
        this.actions.dispatch({ type: "pin_ab_slot", slot: "B", runKey: entry.runKey });
      });

      actionTd.append(btnA, btnB);
      tr.appendChild(actionTd);
      fragment.appendChild(tr);
    }

    this.runHistoryBody.appendChild(fragment);
  }

  private renderTraceDrawer(state: MissionControlState): void {
    this.traceDrawer.classList.toggle("trace-drawer-collapsed", !state.traceDrawerOpen);
    this.btnToggleDrawer.setAttribute("aria-expanded", String(state.traceDrawerOpen));
    this.btnToggleDrawer.textContent = state.traceDrawerOpen ? "▾ Live Trace" : "▸ Live Trace";
    this.btnTracePause.textContent = state.tracePaused ? "Resume" : "Pause";
    this.btnTracePause.setAttribute("aria-pressed", String(state.tracePaused));
    this.tracePausedBadge.hidden = !state.tracePaused;
    if (state.tracePaused && state.droppedTracesWhilePaused > 0) {
      this.tracePausedBadge.textContent = `PAUSED (+${state.droppedTracesWhilePaused} dropped)`;
    } else {
      this.tracePausedBadge.textContent = "PAUSED";
    }

    const filterBtns = document.querySelectorAll<HTMLButtonElement>("[data-trace-filter]");
    for (const btn of filterBtns) {
      const isActive = btn.dataset.traceFilter === state.traceFilter;
      btn.classList.toggle("filter-active", isActive);
      btn.setAttribute("aria-pressed", String(isActive));
    }

    const allTraces = state.traces.toArray();
    this.traceCount.textContent = `${allTraces.length} / ${TRACE_BUFFER_CAP}`;

    const lastTrace = allTraces.length > 0 ? allTraces[allTraces.length - 1] : null;
    const traceKey = `${state.traceDrawerOpen}:${state.traceFilter}:${allTraces.length}:${lastTrace?.ts_us ?? 0}:${lastTrace?.message ?? ""}`;
    if (traceKey === this.lastRenderedTraceKey) {
      return;
    }
    this.lastRenderedTraceKey = traceKey;

    if (!state.traceDrawerOpen) {
      return;
    }

    const visible =
      state.traceFilter === "all"
        ? allTraces
        : allTraces.filter((ev) => ev.level === state.traceFilter);

    this.traceBody.replaceChildren();
    if (visible.length === 0) {
      const empty = document.createElement("div");
      empty.className = "trace-empty";
      empty.textContent =
        allTraces.length === 0
          ? "Waiting for server TraceEvent frames..."
          : `No ${state.traceFilter.toUpperCase()} trace events in current buffer.`;
      this.traceBody.appendChild(empty);
      return;
    }

    const fragment = document.createDocumentFragment();
    for (let i = visible.length - 1; i >= 0; i -= 1) {
      const ev = visible[i];
      if (!ev) continue;
      const row = document.createElement("div");
      row.className = "trace-row";

      const tsSpan = document.createElement("span");
      tsSpan.className = "trace-ts";
      tsSpan.textContent = formatTraceTsUs(ev.ts_us);

      const lvlSpan = document.createElement("span");
      lvlSpan.className = `trace-lvl trace-lvl-${ev.level}`;
      lvlSpan.textContent = ev.level.toUpperCase();

      const targetSpan = document.createElement("span");
      targetSpan.className = "trace-target";
      targetSpan.textContent = ev.target;

      const msgSpan = document.createElement("span");
      msgSpan.className = "trace-msg";
      msgSpan.textContent = ev.message;

      row.append(tsSpan, lvlSpan, targetSpan, msgSpan);
      fragment.appendChild(row);
    }

    this.traceBody.appendChild(fragment);
  }
}
