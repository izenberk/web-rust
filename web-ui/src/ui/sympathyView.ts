import type { RunTerminationReason } from "../generated/protocol/RunTerminationReason";
import type { SympathyExperimentMode } from "../generated/protocol/SympathyExperimentMode";
import type { SympathyJobRequest } from "../generated/protocol/SympathyJobRequest";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import {
  formatBytes,
  formatCount,
  formatLatencyUs,
  formatNsPerOpX100,
  formatOpsPerSec,
  formatSignedBytes,
  formatSpeedupX100,
  formatSympathyModeLabel,
  formatSympathyModeShort,
} from "../charts/scale";
import { drawSympathyLayoutCanvas, drawSympathySpeedupChart } from "../charts/sympathyCanvas";
import { validateSympathyJobRequest } from "../protocol/codec";
import type { MissionControlState } from "../state/store";

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required Sympathy Lab DOM element: #${id}`);
  }
  return el as T;
}

/**
 * Pure helper formatting honest speedup headlines across normal wins, slowdowns (`< 1.00x`),
 * and cancelled runs without misrepresenting inversions as "faster".
 */
export function formatSympathySpeedupHeadline(summary: SympathyRunSummary): string {
  if (summary.terminated_reason === "cancelled") {
    return "Cancelled";
  }
  if (summary.speedup_x100 <= 0) {
    return "N/A";
  }
  if (summary.speedup_x100 < 100) {
    return `${formatSpeedupX100(summary.speedup_x100)} (slower)`;
  }
  return `${formatSpeedupX100(summary.speedup_x100)} faster`;
}

/**
 * Pure helper mapping all three `RunTerminationReason` states to accurate badge labels & classes.
 */
export function sympathyTerminationBadge(reason: RunTerminationReason): {
  readonly label: string;
  readonly cls: string;
} {
  switch (reason) {
    case "completed":
      return { label: "OK", cls: "term-badge term-ok mono" };
    case "timeout_clamped":
      return { label: "TIME-CAP", cls: "term-badge term-warn mono" };
    case "cancelled":
      return { label: "CANCELLED", cls: "term-badge term-err mono" };
  }
}

/**
 * Pure helper returning a neutral host-environment advisory whenever raw observed speedup
 * is muted (`<= 1.05x`) or host parallelism is `< 2`, honoring Spec 20 Measurement Honesty.
 */
export function deriveHostAdvisory(summary: SympathyRunSummary): string | null {
  if (summary.mode === "false_sharing" && summary.host_available_parallelism < 2) {
    return `Host advisory: server reports ${summary.host_available_parallelism} logical core; multi-core MESI cache-line bouncing requires >= 2 cores.`;
  }
  if (summary.speedup_x100 > 0 && summary.speedup_x100 <= 105) {
    return `Host advisory: observed ${formatSpeedupX100(summary.speedup_x100)} ratio on ${summary.host_available_parallelism} logical cores (transient VPS CPU steal or cache residency variance; raw timings preserved).`;
  }
  return null;
}

/**
 * Isolated DOM & HiDPI Canvas controller for Module 02 (`02 Sympathy Lab`) on `/lab`.
 */
export class SympathyLabView {
  private readonly submitSympathyJob: (req: SympathyJobRequest) => void;

  private readonly form = requireEl<HTMLFormElement>("sympathy-job-form");
  private readonly inputMode = requireEl<HTMLSelectElement>("sympathy-mode");
  private readonly fsFields = requireEl<HTMLElement>("sympathy-fs-fields");
  private readonly aosFields = requireEl<HTMLElement>("sympathy-aos-fields");
  private readonly inputThreads = requireEl<HTMLInputElement>("sympathy-threads");
  private readonly inputIters = requireEl<HTMLInputElement>("sympathy-iters");
  private readonly inputEntities = requireEl<HTMLInputElement>("sympathy-entities");
  private readonly inputPasses = requireEl<HTMLInputElement>("sympathy-passes");
  private readonly formError = requireEl<HTMLElement>("sympathy-form-error");
  private readonly btnSubmit = requireEl<HTMLButtonElement>("btn-submit-sympathy");

  // Live progress bar
  private readonly progressWrap = requireEl<HTMLElement>("sympathy-progress-wrap");
  private readonly progressLabel = requireEl<HTMLElement>("sympathy-progress-label");
  private readonly progressFill = requireEl<HTMLElement>("sympathy-progress-fill");

  // Paired A/B summary cards
  private readonly runSourceBadge = requireEl<HTMLElement>("sympathy-source-badge");
  private readonly baselineTitle = requireEl<HTMLElement>("sympathy-baseline-title");
  private readonly baselineMetrics = requireEl<HTMLElement>("sympathy-baseline-metrics");
  private readonly baselineBadge = requireEl<HTMLElement>("sympathy-baseline-badge");
  private readonly speedupValue = requireEl<HTMLElement>("sympathy-speedup-value");
  private readonly speedupDetail = requireEl<HTMLElement>("sympathy-speedup-detail");
  private readonly optimizedTitle = requireEl<HTMLElement>("sympathy-optimized-title");
  private readonly optimizedMetrics = requireEl<HTMLElement>("sympathy-optimized-metrics");
  private readonly optimizedBadge = requireEl<HTMLElement>("sympathy-optimized-badge");
  private readonly hostAdvisory = requireEl<HTMLElement>("sympathy-host-advisory");

  // Canvases & history
  private readonly canvasLayout = requireEl<HTMLCanvasElement>("canvas-sympathy-layout");
  private readonly canvasSpeedup = requireEl<HTMLCanvasElement>("canvas-sympathy-speedup");
  private readonly historyBody = requireEl<HTMLTableSectionElement>("sympathy-history-body");

  private lastHistoryKey = "";
  private lastLayoutCanvasKey = "";
  private lastSpeedupCanvasKey = "";

  constructor(submitSympathyJob: (req: SympathyJobRequest) => void) {
    this.submitSympathyJob = submitSympathyJob;
    this.bindEvents();
    this.syncFieldVisibility();
  }

  public invalidateCanvases(): void {
    this.lastLayoutCanvasKey = "";
    this.lastSpeedupCanvasKey = "";
  }

  public applyPreset(req: SympathyJobRequest): void {
    this.inputMode.value = req.mode;
    if (req.mode === "false_sharing") {
      this.inputThreads.value = String(req.threads);
      this.inputIters.value = String(req.iterations_per_thread);
    } else {
      this.inputEntities.value = String(req.entity_count);
      this.inputPasses.value = String(req.passes);
    }
    this.formError.hidden = true;
    this.syncFieldVisibility();
  }

  private bindEvents(): void {
    const presetButtons = document.querySelectorAll<HTMLButtonElement>("[data-sympathy-preset]");
    const clearPresetActive = (): void => {
      for (const b of presetButtons) {
        b.classList.remove("btn-preset-active");
        b.setAttribute("aria-pressed", "false");
      }
    };

    this.inputMode.addEventListener("change", () => {
      this.syncFieldVisibility();
      clearPresetActive();
      const mode = this.currentSelectedMode();
      drawSympathyLayoutCanvas(this.canvasLayout, mode, Number(this.inputThreads.value) || 4);
    });

    for (const el of [this.inputThreads, this.inputIters, this.inputEntities, this.inputPasses]) {
      el.addEventListener("input", () => {
        clearPresetActive();
        if (el === this.inputThreads && this.currentSelectedMode() === "false_sharing") {
          drawSympathyLayoutCanvas(
            this.canvasLayout,
            "false_sharing",
            Number(this.inputThreads.value) || 4,
          );
        }
      });
    }

    for (const btn of presetButtons) {
      btn.setAttribute("aria-pressed", "false");
      btn.addEventListener("click", () => {
        const preset = btn.dataset.sympathyPreset;
        const mode = this.currentSelectedMode();
        if (mode === "false_sharing") {
          if (preset === "quick") {
            this.inputThreads.value = "2";
            this.inputIters.value = "2000000";
          } else if (preset === "standard") {
            this.inputThreads.value = "4";
            this.inputIters.value = "10000000";
          } else if (preset === "heavy") {
            this.inputThreads.value = "4";
            this.inputIters.value = "35000000";
          }
        } else {
          if (preset === "quick") {
            this.inputEntities.value = "65536";
            this.inputPasses.value = "2";
          } else if (preset === "standard") {
            this.inputEntities.value = "262144";
            this.inputPasses.value = "4";
          } else if (preset === "heavy") {
            this.inputEntities.value = "262144";
            this.inputPasses.value = "12";
          }
        }
        clearPresetActive();
        btn.classList.add("btn-preset-active");
        btn.setAttribute("aria-pressed", "true");
        this.formError.hidden = true;
        drawSympathyLayoutCanvas(this.canvasLayout, mode, Number(this.inputThreads.value) || 4);
      });
    }

    this.form.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const mode = this.currentSelectedMode();
      const candidate: SympathyJobRequest =
        mode === "false_sharing"
          ? {
              mode: "false_sharing",
              threads: Number(this.inputThreads.value),
              iterations_per_thread: Number(this.inputIters.value),
            }
          : {
              mode: "aos_vs_soa",
              entity_count: Number(this.inputEntities.value),
              passes: Number(this.inputPasses.value),
            };
      const checked = validateSympathyJobRequest(candidate);
      if (!checked.ok) {
        this.formError.textContent = checked.error.detail;
        this.formError.hidden = false;
        return;
      }
      this.formError.hidden = true;
      this.submitSympathyJob(checked.value);
    });
  }

  private currentSelectedMode(): SympathyExperimentMode {
    return this.inputMode.value === "aos_vs_soa" ? "aos_vs_soa" : "false_sharing";
  }

  private syncFieldVisibility(): void {
    const isFs = this.currentSelectedMode() === "false_sharing";
    this.fsFields.hidden = !isFs;
    this.aosFields.hidden = isFs;
  }

  public render(state: MissionControlState): void {
    const canSubmit = state.connection.status === "connected" && state.queueStatus?.your_job_id === null;
    this.btnSubmit.disabled = !canSubmit;

    // Live progress indicator
    const prog = state.sympathyProgress;
    if (prog) {
      this.progressWrap.hidden = false;
      const phaseName = prog.phase === "baseline" ? "Phase A · Baseline" : "Phase B · Optimized";
      this.progressLabel.textContent = `Job #${prog.job_id} (${formatSympathyModeShort(prog.mode)}) — ${phaseName} · ${prog.progress_pct}% (${formatCount(prog.ops_completed)} ops, ${prog.elapsed_ms} ms)`;
      this.progressFill.style.width = `${Math.max(4, Math.min(100, prog.progress_pct))}%`;
    } else {
      this.progressWrap.hidden = true;
    }

    const s = state.latestSympathy;
    const sourceBadge = sympathyTerminationBadge(s.terminated_reason);
    this.runSourceBadge.textContent = state.sympathyIsBaseline
      ? "PRE-POPULATED BASELINE"
      : `LIVE RUN #${s.job_id} · ${s.elapsed_ms} ms${s.terminated_reason === "completed" ? "" : ` · ${sourceBadge.label}`}`;
    this.runSourceBadge.className = state.sympathyIsBaseline
      ? "term-badge term-ok mono"
      : sourceBadge.cls;

    const isFs = s.mode === "false_sharing";
    this.baselineTitle.textContent = isFs
      ? `PackedCounters (${s.effective_threads} threads → 1 cache line)`
      : `AoS Vec<Entity> (64 B stride, 25% hot)`;
    this.baselineMetrics.textContent =
      `${formatNsPerOpX100(s.baseline.ns_per_op_x100)} · ${formatOpsPerSec(s.baseline.ops_per_sec)} · ` +
      `${formatLatencyUs(s.baseline.elapsed_us)} · ${formatBytes(s.baseline.bytes_processed)} · ` +
      `line util ${s.baseline.cache_line_util_pct}%`;
    const baseBadge = sympathyTerminationBadge(s.baseline.terminated_reason);
    this.baselineBadge.textContent = baseBadge.label;
    this.baselineBadge.className = baseBadge.cls;

    this.optimizedTitle.textContent = isFs
      ? `PaddedCounters (${s.effective_threads} isolated 64 B lines)`
      : `SoA EntityColumns (contiguous hot floats, 100% util)`;
    this.optimizedMetrics.textContent =
      `${formatNsPerOpX100(s.optimized.ns_per_op_x100)} · ${formatOpsPerSec(s.optimized.ops_per_sec)} · ` +
      `${formatLatencyUs(s.optimized.elapsed_us)} · ${formatBytes(s.optimized.bytes_processed)} · ` +
      `line util ${s.optimized.cache_line_util_pct}%`;
    const optBadge = sympathyTerminationBadge(s.optimized.terminated_reason);
    this.optimizedBadge.textContent = optBadge.label;
    this.optimizedBadge.className = optBadge.cls;

    this.speedupValue.textContent = formatSympathySpeedupHeadline(s);
    const checksumParity =
      s.mode === "aos_vs_soa"
        ? s.baseline.checksum === s.optimized.checksum
          ? `checksum parity OK (0x${s.baseline.checksum.toString(16)})`
          : "time-bounded partial checksums"
        : `sum ${formatCount(s.optimized.checksum)}`;
    this.speedupDetail.textContent =
      `${formatSympathyModeLabel(s.mode)} · hot-loop alloc Δ ${formatSignedBytes(s.alloc_bytes_delta)} (${s.alloc_count_delta} allocs) · ` +
      `${s.effective_threads} worker${s.effective_threads === 1 ? "" : "s"} / ${s.host_available_parallelism} host cores · ${checksumParity}`;

    const advisory = deriveHostAdvisory(s);
    if (advisory) {
      this.hostAdvisory.hidden = false;
      this.hostAdvisory.textContent = advisory;
    } else {
      this.hostAdvisory.hidden = true;
    }

    // Drive layout canvas from current form selection (never reverting on 10 Hz ticks),
    // and skip redundant canvas redraws when neither geometry nor summary changed.
    const layoutMode = this.currentSelectedMode();
    const rawThreads = Number(this.inputThreads.value);
    const layoutThreads = Number.isFinite(rawThreads)
      ? Math.max(2, Math.min(8, Math.round(rawThreads)))
      : s.effective_threads;
    const layoutKey = `${layoutMode}:${layoutThreads}`;
    if (layoutKey !== this.lastLayoutCanvasKey) {
      this.lastLayoutCanvasKey = layoutKey;
      drawSympathyLayoutCanvas(this.canvasLayout, layoutMode, layoutThreads);
    }

    const speedupKey = `${state.sympathyIsBaseline ? "base" : "live"}:${s.job_id}:${s.mode}:${s.speedup_x100}:${s.baseline.ns_per_op_x100}:${s.optimized.ns_per_op_x100}`;
    if (speedupKey !== this.lastSpeedupCanvasKey) {
      this.lastSpeedupCanvasKey = speedupKey;
      drawSympathySpeedupChart(this.canvasSpeedup, s);
    }

    this.renderHistory(state);
  }

  private renderHistory(state: MissionControlState): void {
    const entries = state.sympathyHistory.toArray();
    const key = entries.map((e) => e.runKey).join(",");
    if (key === this.lastHistoryKey) {
      return;
    }
    this.lastHistoryKey = key;

    const frag = document.createDocumentFragment();
    if (entries.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 8;
      td.className = "muted empty-cell";
      td.textContent =
        "No live Sympathy Lab runs recorded in this session yet — run False Sharing or AoS vs. SoA above.";
      tr.appendChild(td);
      frag.appendChild(tr);
      this.historyBody.replaceChildren(frag);
      return;
    }

    for (let i = entries.length - 1; i >= 0; i -= 1) {
      const entry = entries[i];
      if (!entry) {
        continue;
      }
      const r = entry.summary;
      const tr = document.createElement("tr");
      const cells = [
        `#${r.job_id}`,
        formatSympathyModeShort(r.mode),
        r.terminated_reason === "completed" ? "OK" : r.terminated_reason.toUpperCase(),
        `${r.elapsed_ms} ms`,
        formatNsPerOpX100(r.baseline.ns_per_op_x100),
        formatNsPerOpX100(r.optimized.ns_per_op_x100),
        formatSpeedupX100(r.speedup_x100),
        `${formatSignedBytes(r.alloc_bytes_delta)} (${r.alloc_count_delta})`,
      ];
      for (const text of cells) {
        const td = document.createElement("td");
        td.textContent = text;
        tr.appendChild(td);
      }
      frag.appendChild(tr);
    }

    this.historyBody.replaceChildren(frag);
  }
}
