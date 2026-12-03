import type { LoadProgressTick } from "../generated/protocol/LoadProgressTick";
import type { LoadRunSummary } from "../generated/protocol/LoadRunSummary";
import { computeChartMetrics, wrapCanvasText } from "../ui/responsive";
import { computeSeriesRange, formatLatencyUs, formatModeShort } from "./scale";

export const LATENCY_EMPTY_PROMPT =
  "Submit or spectate a Load Arena run to stream live HDR tail-latency percentiles";
export const AB_COMPARE_EMPTY_PROMPT =
  "Run two benchmark modes (or pin A and B from Run History) to compare tail latency side-by-side";

function drawCenteredEmptyPrompt(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  prompt: string,
  maxPromptChars: number,
  fontSizePx: number,
): void {
  const lines = wrapCanvasText(prompt, maxPromptChars);
  if (lines.length === 0) {
    return;
  }
  const lineHeight = fontSizePx + 6;
  const totalHeight = lines.length * lineHeight;
  const startY = (height - totalHeight) / 2 + lineHeight / 2;

  ctx.fillStyle = "#64748b";
  ctx.font = `${fontSizePx}px ui-monospace, SFMono-Regular, Menlo, monospace`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (line !== undefined) {
      ctx.fillText(line, width / 2, startY + i * lineHeight);
    }
  }
}

interface CanvasSurface {
  readonly ctx: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
}

function prepareCanvas(canvas: HTMLCanvasElement, fallbackW: number, fallbackH: number): CanvasSurface | null {
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return null;
  }
  const rawDpr = typeof window !== "undefined" ? window.devicePixelRatio : 1;
  const dpr = Number.isFinite(rawDpr) ? Math.max(1, Math.min(rawDpr, 2)) : 1;
  const rect = canvas.getBoundingClientRect();
  const cssW = Math.max(1, Math.round(rect.width || fallbackW));
  const cssH = Math.max(1, Math.round(rect.height || fallbackH));
  const targetW = Math.round(cssW * dpr);
  const targetH = Math.round(cssH * dpr);

  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);
  return { ctx, width: cssW, height: cssH };
}

/**
 * Draws a crisp 10 Hz Always-On Runtime HUD sparkline over a bounded sample array.
 */
export function drawSparkline(
  canvas: HTMLCanvasElement,
  values: readonly number[],
  strokeColor: string,
  fillColor: string,
): void {
  const surface = prepareCanvas(canvas, 132, 34);
  if (!surface) {
    return;
  }
  const { ctx, width, height } = surface;
  const padX = 2;
  const padY = 4;
  const plotW = Math.max(1, width - padX * 2);
  const plotH = Math.max(1, height - padY * 2);

  // Subtle baseline
  ctx.strokeStyle = "rgba(148, 163, 184, 0.16)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(padX, height - padY);
  ctx.lineTo(width - padX, height - padY);
  ctx.stroke();

  const finiteValues = values.filter((v) => Number.isFinite(v));
  if (finiteValues.length < 2) {
    return;
  }

  const { min, max } = computeSeriesRange(finiteValues, true);
  const span = Math.max(1, max - min);
  const stepX = plotW / Math.max(1, finiteValues.length - 1);

  ctx.beginPath();
  for (let i = 0; i < finiteValues.length; i += 1) {
    const val = finiteValues[i] ?? min;
    const x = padX + i * stepX;
    const y = padY + plotH - ((val - min) / span) * plotH;
    if (i === 0) {
      ctx.moveTo(x, y);
    } else {
      ctx.lineTo(x, y);
    }
  }

  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = 1.6;
  ctx.stroke();

  // Area fill under curve
  const lastX = padX + (finiteValues.length - 1) * stepX;
  ctx.lineTo(lastX, height - padY);
  ctx.lineTo(padX, height - padY);
  ctx.closePath();
  ctx.fillStyle = fillColor;
  ctx.fill();

  // Live endpoint pulse dot
  const lastVal = finiteValues[finiteValues.length - 1] ?? min;
  const lastY = padY + plotH - ((lastVal - min) / span) * plotH;
  ctx.beginPath();
  ctx.arc(lastX, lastY, 2.3, 0, Math.PI * 2);
  ctx.fillStyle = strokeColor;
  ctx.fill();
}

const LATENCY_SERIES: ReadonlyArray<{
  readonly label: string;
  readonly color: string;
  readonly pick: (t: LoadProgressTick) => number;
}> = [
  { label: "p50", color: "#34d399", pick: (t) => t.latency.p50_us },
  { label: "p95", color: "#38bdf8", pick: (t) => t.latency.p95_us },
  { label: "p99", color: "#fbbf24", pick: (t) => t.latency.p99_us },
  { label: "p99.9", color: "#fb7185", pick: (t) => t.latency.p999_us },
];

/**
 * Draws the live multi-percentile tail-latency trend chart (`p50`, `p95`, `p99`, `p99.9`).
 */
export function drawLatencyTrend(
  canvas: HTMLCanvasElement,
  ticks: readonly LoadProgressTick[],
): void {
  const surface = prepareCanvas(canvas, 640, 210);
  if (!surface) {
    return;
  }
  const { ctx, width, height } = surface;
  const metrics = computeChartMetrics(width);
  const padL = metrics.padL;
  const padR = metrics.padR;
  const padT = 16;
  const padB = 26;
  const plotW = Math.max(10, width - padL - padR);
  const plotH = Math.max(10, height - padT - padB);

  // Grid background
  ctx.fillStyle = "#0b1118";
  ctx.fillRect(0, 0, width, height);

  if (ticks.length === 0) {
    drawCenteredEmptyPrompt(
      ctx,
      width,
      height,
      LATENCY_EMPTY_PROMPT,
      metrics.maxPromptChars,
      metrics.compact ? 11 : 12,
    );
    return;
  }

  const allVals: number[] = [];
  for (const t of ticks) {
    allVals.push(t.latency.p50_us, t.latency.p95_us, t.latency.p99_us, t.latency.p999_us);
  }
  const range = computeSeriesRange(allVals, true);
  const maxY = range.max * 1.1;

  // Horizontal gridlines + Y-axis labels
  ctx.font = `${metrics.fontSizePx}px ui-monospace, SFMono-Regular, Menlo, monospace`;
  ctx.textAlign = "right";
  ctx.textBaseline = "middle";
  const gridSteps = 4;
  for (let g = 0; g <= gridSteps; g += 1) {
    const frac = g / gridSteps;
    const y = padT + plotH - frac * plotH;
    const val = frac * maxY;

    ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();

    ctx.fillStyle = "#94a3b8";
    ctx.fillText(formatLatencyUs(val), padL - 8, y);
  }

  // X-axis elapsed labels
  const firstElapsed = ticks[0]?.elapsed_ms ?? 0;
  const lastElapsed = ticks[ticks.length - 1]?.elapsed_ms ?? firstElapsed;
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  ctx.fillStyle = "#94a3b8";
  ctx.fillText(`${(firstElapsed / 1000).toFixed(1)}s`, padL, height - padB + 8);
  ctx.textAlign = "right";
  ctx.fillText(`${(lastElapsed / 1000).toFixed(1)}s`, padL + plotW, height - padB + 8);

  const count = ticks.length;
  for (const series of LATENCY_SERIES) {
    ctx.beginPath();
    ctx.strokeStyle = series.color;
    ctx.lineWidth = 2;
    for (let i = 0; i < count; i += 1) {
      const tick = ticks[i];
      if (!tick) {
        continue;
      }
      const x = count === 1 ? padL + plotW / 2 : padL + (i / (count - 1)) * plotW;
      const y = padT + plotH - (series.pick(tick) / maxY) * plotH;
      if (i === 0) {
        ctx.moveTo(x, y);
      } else {
        ctx.lineTo(x, y);
      }
    }
    if (count === 1) {
      const only = ticks[0];
      if (only) {
        const y = padT + plotH - (series.pick(only) / maxY) * plotH;
        ctx.arc(padL + plotW / 2, y, 3, 0, Math.PI * 2);
        ctx.fillStyle = series.color;
        ctx.fill();
      }
    } else {
      ctx.stroke();
    }
  }
}

/**
 * Draws a grouped side-by-side percentile bar chart comparing Slot A vs Slot B.
 */
export function drawAbComparisonChart(
  canvas: HTMLCanvasElement,
  slotA: LoadRunSummary | null,
  slotB: LoadRunSummary | null,
): void {
  const surface = prepareCanvas(canvas, 640, 190);
  if (!surface) {
    return;
  }
  const { ctx, width, height } = surface;
  const metrics = computeChartMetrics(width);
  ctx.fillStyle = "#0b1118";
  ctx.fillRect(0, 0, width, height);

  if (!slotA || !slotB) {
    drawCenteredEmptyPrompt(
      ctx,
      width,
      height,
      AB_COMPARE_EMPTY_PROMPT,
      metrics.maxPromptChars,
      metrics.compact ? 11 : 12,
    );
    return;
  }

  const buckets: ReadonlyArray<{ readonly label: string; readonly a: number; readonly b: number }> = [
    { label: "p50", a: slotA.latency.p50_us, b: slotB.latency.p50_us },
    { label: "p95", a: slotA.latency.p95_us, b: slotB.latency.p95_us },
    { label: "p99", a: slotA.latency.p99_us, b: slotB.latency.p99_us },
    { label: "p99.9", a: slotA.latency.p999_us, b: slotB.latency.p999_us },
    { label: "max", a: slotA.latency.max_us, b: slotB.latency.max_us },
  ];

  const vals: number[] = [];
  for (const b of buckets) {
    vals.push(b.a, b.b);
  }
  const maxVal = computeSeriesRange(vals, true).max * 1.15;

  const stackedLegend = metrics.stackedLegend;
  const padL = metrics.padL;
  const padR = metrics.padR;
  const padT = stackedLegend ? 40 : 26;
  const padB = 28;
  const plotW = Math.max(10, width - padL - padR);
  const plotH = Math.max(10, height - padT - padB);

  // Legend (stacks cleanly on narrow mobile canvases)
  ctx.font = `${metrics.fontSizePx}px ui-monospace, SFMono-Regular, Menlo, monospace`;
  ctx.textBaseline = "middle";
  ctx.textAlign = "left";
  ctx.fillStyle = "#38bdf8";
  ctx.fillRect(padL, 8, 10, 10);
  ctx.fillStyle = "#e2e8f0";
  ctx.fillText(`A: #${slotA.job_id} ${formatModeShort(slotA.mode)}`, padL + 15, 13);

  const bLegendX = stackedLegend ? padL : Math.max(padL + 180, Math.min(width - 180, padL + 220));
  const bLegendY = stackedLegend ? 22 : 8;
  ctx.fillStyle = "#34d399";
  ctx.fillRect(bLegendX, bLegendY, 10, 10);
  ctx.fillStyle = "#e2e8f0";
  ctx.fillText(`B: #${slotB.job_id} ${formatModeShort(slotB.mode)}`, bLegendX + 15, bLegendY + 5);

  // Horizontal grid
  ctx.textAlign = "right";
  for (let g = 0; g <= 3; g += 1) {
    const frac = g / 3;
    const y = padT + plotH - frac * plotH;
    ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();
    ctx.fillStyle = "#94a3b8";
    ctx.fillText(formatLatencyUs(frac * maxVal), padL - 8, y);
  }

  const groupW = plotW / buckets.length;
  const barW = Math.max(6, Math.min(28, groupW * 0.28));

  for (let i = 0; i < buckets.length; i += 1) {
    const bucket = buckets[i];
    if (!bucket) {
      continue;
    }
    const center = padL + i * groupW + groupW / 2;
    const hA = (bucket.a / maxVal) * plotH;
    const hB = (bucket.b / maxVal) * plotH;

    ctx.fillStyle = "#38bdf8";
    ctx.fillRect(center - barW - 2, padT + plotH - hA, barW, hA);

    ctx.fillStyle = "#34d399";
    ctx.fillRect(center + 2, padT + plotH - hB, barW, hB);

    ctx.fillStyle = "#cbd5e1";
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.fillText(bucket.label, center, padT + plotH + 8);
  }
}
