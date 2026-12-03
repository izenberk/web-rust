import type { LoadBenchmarkMode } from "../generated/protocol/LoadBenchmarkMode";
import type { LoadJobRequest } from "../generated/protocol/LoadJobRequest";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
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
  type ActiveTab,
  type DocsSection,
  type LoadRunEntry,
  type MissionControlState,
  type StoreEvent,
  type TraceFilterLevel,
} from "../state/store";
import { isCompactViewport } from "./responsive";

export interface ViewActions {
  readonly dispatch: (event: StoreEvent) => void;
  readonly submitJob: (req: LoadJobRequest) => void;
  readonly cancelJob: (jobId: number) => void;
  readonly reconnect: () => void;
  readonly onArlogVisible?: () => void;
  readonly onDocsSectionRender?: (section: DocsSection) => void;
}

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required Mission Control DOM element: #${id}`);
  }
  return el as T;
}

function terminationBadgeMeta(reason: LoadRunSummary["terminated_reason"]): {
  readonly label: string;
  readonly cls: string;
} {
  switch (reason) {
    case "completed":
      return { label: "OK", cls: "term-badge term-ok" };
    case "timeout_clamped":
      return { label: "TIMEOUT-CLAMPED", cls: "term-badge term-warn" };
    case "cancelled":
      return { label: "CANCELLED", cls: "term-badge term-err" };
  }
}

/**
 * 4-zone Mission Control DOM & Canvas view with rAF coalescing and strict textContent rendering.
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

  // Navigation & panels
  private readonly btnNavToggle = requireEl<HTMLButtonElement>("btn-nav-toggle");
  private readonly btnNavClose = requireEl<HTMLButtonElement>("btn-nav-close");
  private readonly navBackdrop = requireEl<HTMLElement>("nav-backdrop");
  private readonly navRail = requireEl<HTMLElement>("nav-rail");
  private readonly mobileTabBar = requireEl<HTMLElement>("mobile-tab-bar");
  private readonly stageMain = requireEl<HTMLElement>("stage-main");
  private readonly navOverview = requireEl<HTMLButtonElement>("nav-overview");
  private readonly navLoadArena = requireEl<HTMLButtonElement>("nav-load-arena");
  private readonly navArlog = requireEl<HTMLButtonElement>("nav-arlog");
  private readonly navDocs = requireEl<HTMLButtonElement>("nav-docs");
  private readonly navSeqMeta = requireEl<HTMLElement>("nav-seq-meta");
  private readonly panelOverview = requireEl<HTMLElement>("panel-overview");
  private readonly panelLoadArena = requireEl<HTMLElement>("panel-load-arena");
  private readonly panelArlog = requireEl<HTMLElement>("panel-arlog");
  private readonly panelDocs = requireEl<HTMLElement>("panel-docs");
  private readonly btnLaunchArena = requireEl<HTMLButtonElement>("btn-launch-arena");
  private readonly globalNotice = requireEl<HTMLElement>("global-notice");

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
  private readonly btnToggleDrawer = requireEl<HTMLButtonElement>("btn-toggle-drawer");
  private readonly traceCount = requireEl<HTMLElement>("trace-count");
  private readonly tracePausedBadge = requireEl<HTMLElement>("trace-paused-badge");
  private readonly btnTracePause = requireEl<HTMLButtonElement>("btn-trace-pause");
  private readonly btnTraceClear = requireEl<HTMLButtonElement>("btn-trace-clear");
  private readonly traceBody = requireEl<HTMLElement>("trace-body");

  private lastRenderedRunHistoryKey = "";
  private lastRenderedTraceKey = "";
  private lastNavDrawerOpen = false;
  private resizeObserver: ResizeObserver | null = null;

  constructor(actions: ViewActions) {
    this.actions = actions;
    this.bindEvents();
  }

  dispose(): void {
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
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
    const selectTab = (tab: ActiveTab) => {
      this.actions.dispatch({ type: "select_tab", tab });
    };

    this.navOverview.addEventListener("click", () => selectTab("overview"));
    this.navLoadArena.addEventListener("click", () => selectTab("load_arena"));
    this.navArlog.addEventListener("click", () => selectTab("arlog"));
    this.navDocs.addEventListener("click", () => selectTab("docs"));
    this.btnLaunchArena.addEventListener("click", () => selectTab("load_arena"));
    this.btnReconnect.addEventListener("click", () => this.actions.reconnect());

    this.btnNavToggle.addEventListener("click", () => {
      this.actions.dispatch({ type: "toggle_nav_drawer" });
    });

    const closeNavDrawer = (restoreFocus: boolean): void => {
      if (this.latestState?.navDrawerOpen) {
        this.actions.dispatch({ type: "set_nav_drawer", open: false });
        if (restoreFocus) {
          this.btnNavToggle.focus();
        }
      }
    };

    this.btnNavClose.addEventListener("click", () => closeNavDrawer(true));
    this.navBackdrop.addEventListener("click", () => closeNavDrawer(true));

    document.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape" && this.latestState?.navDrawerOpen) {
        ev.preventDefault();
        closeNavDrawer(true);
      }
    });

    const mobileTabButtons = this.mobileTabBar.querySelectorAll<HTMLButtonElement>("[data-mobile-tab]");
    for (const btn of mobileTabButtons) {
      btn.addEventListener("click", () => {
        const tab = btn.dataset.mobileTab as ActiveTab | undefined;
        if (tab === "overview" || tab === "load_arena" || tab === "arlog" || tab === "docs") {
          selectTab(tab);
        }
      });
    }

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
    for (const btn of presetButtons) {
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
      if (this.latestState?.navDrawerOpen && !isCompactViewport(window.innerWidth)) {
        this.actions.dispatch({ type: "set_nav_drawer", open: false });
        return;
      }
      if (this.latestState) {
        this.scheduleRender(this.latestState);
      }
    };

    window.addEventListener("resize", handleViewportResize);
    window.addEventListener("orientationchange", handleViewportResize);

    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        if (this.latestState) {
          this.scheduleRender(this.latestState);
        }
      });
      this.resizeObserver.observe(this.stageMain);
    }
  }

  private renderNow(state: MissionControlState): void {
    this.renderHud(state);
    this.renderNavAndPanels(state);
    this.renderNotice(state);
    if (state.activeTab === "load_arena") {
      this.renderLoadArena(state);
    }
    this.renderTraceDrawer(state);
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
        this.hudConnBadge.className = "conn-badge conn-connected";
        break;
      case "connecting":
        this.hudConnBadge.textContent =
          state.connection.attempt > 0
            ? `CONNECTING (#${state.connection.attempt})`
            : "CONNECTING";
        this.hudConnBadge.className = "conn-badge conn-connecting";
        break;
      case "disconnected":
        this.hudConnBadge.textContent = `RETRY ${(state.connection.retryInMs / 1000).toFixed(1)}s`;
        this.hudConnBadge.className = "conn-badge conn-disconnected";
        break;
    }

    const hist = state.telemetryHistory.toArray();
    drawSparkline(
      this.canvasHudHeap,
      hist.map((s) => s.heap_in_use_bytes),
      "#34d399",
      "rgba(52, 211, 153, 0.14)",
    );
    drawSparkline(
      this.canvasHudAlloc,
      hist.map((s) => s.alloc_ops_per_sec),
      "#38bdf8",
      "rgba(56, 189, 248, 0.14)",
    );

    this.navSeqMeta.textContent = `seq: ${state.lastSeq ?? "--"} • gaps: ${state.seqGapCount}`;
  }

  private renderNavAndPanels(state: MissionControlState): void {
    const isOverview = state.activeTab === "overview";
    const isLoadArena = state.activeTab === "load_arena";
    const isArlog = state.activeTab === "arlog";
    const isDocs = state.activeTab === "docs";

    this.panelOverview.hidden = !isOverview;
    this.panelLoadArena.hidden = !isLoadArena;
    this.panelArlog.hidden = !isArlog;
    this.panelDocs.hidden = !isDocs;

    this.navOverview.classList.toggle("nav-item-active", isOverview);
    this.navLoadArena.classList.toggle("nav-item-active", isLoadArena);
    this.navArlog.classList.toggle("nav-item-active", isArlog);
    this.navDocs.classList.toggle("nav-item-active", isDocs);

    this.setCurrentAttr(this.navOverview, isOverview);
    this.setCurrentAttr(this.navLoadArena, isLoadArena);
    this.setCurrentAttr(this.navArlog, isArlog);
    this.setCurrentAttr(this.navDocs, isDocs);

    const mobileTabButtons = this.mobileTabBar.querySelectorAll<HTMLButtonElement>("[data-mobile-tab]");
    for (const btn of mobileTabButtons) {
      const active = btn.dataset.mobileTab === state.activeTab;
      btn.classList.toggle("mobile-tab-active", active);
      this.setCurrentAttr(btn, active);
    }

    const drawerOpen = state.navDrawerOpen;
    this.navRail.classList.toggle("nav-rail-open", drawerOpen);
    this.navBackdrop.hidden = !drawerOpen;
    this.btnNavToggle.setAttribute("aria-expanded", String(drawerOpen));
    document.body.classList.toggle("nav-drawer-open", drawerOpen);
    if (drawerOpen && !this.lastNavDrawerOpen) {
      this.btnNavClose.focus();
    }
    this.lastNavDrawerOpen = drawerOpen;

    if (isArlog) {
      this.actions.onArlogVisible?.();
    }
    if (isDocs) {
      this.actions.onDocsSectionRender?.(state.docsSection);
    }
  }

  private setCurrentAttr(el: HTMLElement, isCurrent: boolean): void {
    if (isCurrent) {
      el.setAttribute("aria-current", "page");
    } else {
      el.removeAttribute("aria-current");
    }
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

    this.btnSubmitJob.disabled = state.connection.status !== "connected";

    // Live latency metrics + chart
    const ticks = state.progressHistory.toArray();
    const latestTick = ticks[ticks.length - 1];
    if (latestTick) {
      this.liveChartTitle.textContent = `Live Stream — Job #${latestTick.job_id} (${formatModeShort(latestTick.mode)}) • ${(latestTick.elapsed_ms / 1000).toFixed(1)}s`;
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

    // A/B slots + delta
    const { slotA, slotB } = resolveAbRuns(state);
    this.renderSlotCard(slotA, this.slotATitle, this.slotAMetrics, this.slotABadge, "A");
    this.renderSlotCard(slotB, this.slotBTitle, this.slotBMetrics, this.slotBBadge, "B");

    const comparison = computeAbComparison(slotA, slotB);
    if (comparison) {
      this.deltaHeadline.textContent = `Throughput: ${formatRatio(comparison.throughputRatio, false)}`;
      this.deltaMetrics.textContent = [
        `p50 latency:  ${formatRatio(comparison.p50Ratio, true)}`,
        `p99 latency:  ${formatRatio(comparison.p99Ratio, true)}`,
        `p99.9 tail:   ${formatRatio(comparison.p999Ratio, true)}`,
        `Alloc ops Δ:  ${comparison.allocCountDeltaDiff >= 0 ? "+" : ""}${formatCount(comparison.allocCountDeltaDiff)}`,
        `Heap bytes Δ: ${formatSignedBytes(comparison.allocBytesDeltaDiff)}`,
      ].join("\n");
    } else {
      this.deltaHeadline.textContent = "--";
      this.deltaMetrics.textContent =
        "Pin two completed runs to compute throughput speedup & tail-latency ratios.";
    }
    drawAbComparisonChart(this.canvasAbCompare, slotA, slotB);

    // Run history table (keyed by monotonic ring revision + pinned runKeys)
    const runKey = `${state.runHistory.revision}|${state.slotA?.runKey ?? ""}|${state.slotB?.runKey ?? ""}`;
    if (runKey !== this.lastRenderedRunHistoryKey) {
      this.lastRenderedRunHistoryKey = runKey;
      this.renderRunHistoryTable(
        state.runHistory.toArray(),
        state.slotA?.runKey ?? null,
        state.slotB?.runKey ?? null,
      );
    }
  }

  private renderSlotCard(
    run: LoadRunSummary | null,
    titleEl: HTMLElement,
    metricsEl: HTMLElement,
    badgeEl: HTMLElement,
    slotLabel: "A" | "B",
  ): void {
    if (!run) {
      titleEl.textContent = "No run pinned";
      metricsEl.textContent = `Run a benchmark or click Pin ${slotLabel} in Run History.`;
      badgeEl.hidden = true;
      return;
    }
    titleEl.textContent = `#${run.job_id} — ${formatModeLabel(run.mode)}`;
    metricsEl.textContent = [
      `Throughput: ${formatOpsPerSec(run.ops_per_sec)} (${formatCount(run.total_ops)} ops / ${run.elapsed_ms} ms)`,
      `p50 / p95:  ${formatLatencyUs(run.latency.p50_us)} / ${formatLatencyUs(run.latency.p95_us)}`,
      `p99 / p99.9:${formatLatencyUs(run.latency.p99_us)} / ${formatLatencyUs(run.latency.p999_us)}`,
      `Alloc Δ:    ${formatSignedBytes(run.alloc_bytes_delta)} (${formatCount(run.alloc_count_delta)} allocs)`,
    ].join("\n");

    const badge = terminationBadgeMeta(run.terminated_reason);
    badgeEl.textContent = badge.label;
    badgeEl.className = badge.cls;
    badgeEl.hidden = false;
  }

  private renderRunHistoryTable(
    runs: readonly LoadRunEntry[],
    slotARunKey: number | null,
    slotBRunKey: number | null,
  ): void {
    this.runHistoryBody.replaceChildren();
    if (runs.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 11;
      td.className = "muted empty-cell";
      td.textContent = "No completed runs recorded in this session yet.";
      tr.appendChild(td);
      this.runHistoryBody.appendChild(tr);
      return;
    }

    for (let i = runs.length - 1; i >= 0; i -= 1) {
      const entry = runs[i];
      if (!entry) {
        continue;
      }
      const run = entry.summary;
      const tr = document.createElement("tr");

      const appendCell = (text: string): void => {
        const td = document.createElement("td");
        td.textContent = text;
        tr.appendChild(td);
      };

      appendCell(`#${run.job_id}`);
      appendCell(formatModeShort(run.mode));

      const statusTd = document.createElement("td");
      const badge = document.createElement("span");
      const meta = terminationBadgeMeta(run.terminated_reason);
      badge.className = meta.cls;
      badge.textContent = meta.label;
      statusTd.appendChild(badge);
      tr.appendChild(statusTd);

      appendCell(`${run.elapsed_ms} ms`);
      appendCell(formatOpsPerSec(run.ops_per_sec));
      appendCell(formatLatencyUs(run.latency.p50_us));
      appendCell(formatLatencyUs(run.latency.p95_us));
      appendCell(formatLatencyUs(run.latency.p99_us));
      appendCell(formatLatencyUs(run.latency.p999_us));
      appendCell(formatSignedBytes(run.alloc_bytes_delta));

      const actionTd = document.createElement("td");
      const group = document.createElement("div");
      group.className = "pin-btn-group";

      const btnA = document.createElement("button");
      btnA.type = "button";
      btnA.className =
        slotARunKey === entry.runKey ? "btn btn-xs btn-pin-active-a" : "btn btn-xs";
      btnA.textContent = "Pin A";
      btnA.addEventListener("click", () => {
        this.actions.dispatch({ type: "pin_ab_slot", slot: "A", runKey: entry.runKey });
      });

      const btnB = document.createElement("button");
      btnB.type = "button";
      btnB.className =
        slotBRunKey === entry.runKey ? "btn btn-xs btn-pin-active-b" : "btn btn-xs";
      btnB.textContent = "Pin B";
      btnB.addEventListener("click", () => {
        this.actions.dispatch({ type: "pin_ab_slot", slot: "B", runKey: entry.runKey });
      });

      group.appendChild(btnA);
      group.appendChild(btnB);
      actionTd.appendChild(group);
      tr.appendChild(actionTd);

      this.runHistoryBody.appendChild(tr);
    }
  }

  private renderTraceDrawer(state: MissionControlState): void {
    this.traceBody.hidden = !state.traceDrawerOpen;
    this.btnToggleDrawer.setAttribute("aria-expanded", String(state.traceDrawerOpen));
    this.btnToggleDrawer.textContent = state.traceDrawerOpen ? "▾ Live Trace" : "▸ Live Trace";
    this.btnTracePause.textContent = state.tracePaused ? "Resume" : "Pause";

    if (state.tracePaused) {
      this.tracePausedBadge.hidden = false;
      this.tracePausedBadge.textContent =
        state.droppedTracesWhilePaused > 0
          ? `PAUSED (+${state.droppedTracesWhilePaused} skipped)`
          : "PAUSED";
    } else {
      this.tracePausedBadge.hidden = true;
    }

    const filterBtns = document.querySelectorAll<HTMLButtonElement>("[data-trace-filter]");
    for (const btn of filterBtns) {
      btn.classList.toggle("filter-active", btn.dataset.traceFilter === state.traceFilter);
    }

    const allTraces = state.traces.toArray();
    const filtered =
      state.traceFilter === "all"
        ? allTraces
        : allTraces.filter((entry) => entry.level === state.traceFilter);
    this.traceCount.textContent = `${filtered.length} / ${TRACE_BUFFER_CAP}`;

    if (!state.traceDrawerOpen) {
      return;
    }

    const traceKey = `${state.traces.revision}|${state.traceFilter}`;
    if (traceKey === this.lastRenderedTraceKey) {
      return;
    }
    this.lastRenderedTraceKey = traceKey;

    this.traceBody.replaceChildren();
    if (filtered.length === 0) {
      const empty = document.createElement("div");
      empty.className = "trace-empty";
      empty.textContent = "No trace events matching current filter.";
      this.traceBody.appendChild(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    for (let i = filtered.length - 1; i >= 0; i -= 1) {
      const ev = filtered[i];
      if (!ev) {
        continue;
      }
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

      row.appendChild(tsSpan);
      row.appendChild(lvlSpan);
      row.appendChild(targetSpan);
      row.appendChild(msgSpan);
      frag.appendChild(row);
    }
    this.traceBody.appendChild(frag);
  }
}
