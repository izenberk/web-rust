import type { SympathyExperimentMode } from "../generated/protocol/SympathyExperimentMode";
import type { SympathyRunSummary } from "../generated/protocol/SympathyRunSummary";
import { formatNsPerOpX100, formatOpsPerSec, formatSpeedupX100 } from "./scale";

interface Surface {
  readonly ctx: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
}

function prepareHiDpiCanvas(
  canvas: HTMLCanvasElement,
  fallbackW: number,
  fallbackH: number,
): Surface | null {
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

const THREAD_COLORS = ["#f97316", "#38bdf8", "#a78bfa", "#f43f5e", "#facc15", "#2dd4bf", "#fb923c", "#60a5fa"];

/**
 * Renders an exact 64-byte hardware cache-line and memory-layout diagram for either
 * False Sharing (`PackedCounters` vs. `PaddedCounters`) or Memory Layout (`AoS` vs. `SoA`).
 */
export function drawSympathyLayoutCanvas(
  canvas: HTMLCanvasElement,
  mode: SympathyExperimentMode,
  threads: number,
): void {
  const surface = prepareHiDpiCanvas(canvas, 640, 210);
  if (!surface) {
    return;
  }
  const { ctx, width, height } = surface;
  const padX = 14;
  const usableW = Math.max(200, width - padX * 2);
  const clampedThreads = Math.max(2, Math.min(8, Math.round(threads)));

  ctx.textBaseline = "middle";
  ctx.font = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";

  if (mode === "false_sharing") {
    // Top section: PackedCounters (1 single 64 B cache line shared across all threads)
    ctx.fillStyle = "#fb7185";
    ctx.textAlign = "left";
    ctx.fillText(
      `BASELINE · PackedCounters ([AtomicU64; 8] = 64 B) — ${clampedThreads} threads fighting over 1 cache line`,
      padX,
      18,
    );

    const rowY = 34;
    const rowH = 34;
    const slotW = usableW / 8;

    for (let i = 0; i < 8; i += 1) {
      const x = padX + i * slotW;
      const active = i < clampedThreads;
      ctx.fillStyle = active ? `${THREAD_COLORS[i] ?? "#f97316"}33` : "rgba(30, 41, 59, 0.45)";
      ctx.strokeStyle = active ? (THREAD_COLORS[i] ?? "#f97316") : "rgba(71, 85, 105, 0.5)";
      ctx.lineWidth = active ? 1.5 : 1;
      ctx.fillRect(x + 1, rowY, slotW - 2, rowH);
      ctx.strokeRect(x + 1, rowY, slotW - 2, rowH);

      ctx.fillStyle = active ? "#f3f4f6" : "#64748b";
      ctx.textAlign = "center";
      ctx.font = "600 10px ui-monospace, SFMono-Regular, Menlo, monospace";
      ctx.fillText(active ? `T${i} (8B)` : "idle 8B", x + slotW / 2, rowY + rowH / 2);
    }

    // Outer red cache-line boundary highlight
    ctx.strokeStyle = "#f43f5e";
    ctx.lineWidth = 2;
    ctx.strokeRect(padX, rowY - 2, usableW, rowH + 4);

    ctx.fillStyle = "#fda4af";
    ctx.textAlign = "left";
    ctx.font = "500 10px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(
      "MESI Coherency Bounce: every fetch_add invalidates L1/L2 cache line [0..63 B] on peer cores",
      padX,
      rowY + rowH + 14,
    );

    // Bottom section: PaddedCounters (each thread owns its own 64 B cache line)
    const optLabelY = 104;
    ctx.fillStyle = "#34d399";
    ctx.font = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(
      `OPTIMIZED · PaddedCounters (#[repr(C, align(64))]) — ${clampedThreads} isolated 64 B cache lines`,
      padX,
      optLabelY,
    );

    const shownLines = Math.min(clampedThreads, 4);
    const lineH = Math.min(20, Math.floor((height - optLabelY - 26) / shownLines) - 4);
    const counterW = usableW / 8;

    for (let i = 0; i < shownLines; i += 1) {
      const y = optLabelY + 14 + i * (lineH + 4);
      const color = THREAD_COLORS[i] ?? "#10b981";

      // 8 B active AtomicU64
      ctx.fillStyle = `${color}3d`;
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.4;
      ctx.fillRect(padX, y, counterW, lineH);
      ctx.strokeRect(padX, y, counterW, lineH);

      ctx.fillStyle = "#f8fafc";
      ctx.textAlign = "center";
      ctx.font = "600 9.5px ui-monospace, SFMono-Regular, Menlo, monospace";
      ctx.fillText(`T${i} 8B`, padX + counterW / 2, y + lineH / 2);

      // 56 B explicit alignment padding
      ctx.fillStyle = "rgba(16, 185, 129, 0.08)";
      ctx.strokeStyle = "rgba(16, 185, 129, 0.35)";
      ctx.lineWidth = 1;
      ctx.fillRect(padX + counterW + 2, y, usableW - counterW - 2, lineH);
      ctx.strokeRect(padX + counterW + 2, y, usableW - counterW - 2, lineH);

      ctx.fillStyle = "#6ee7b7";
      ctx.textAlign = "left";
      ctx.fillText(
        `56 B cache-line padding [offset +${i * 64} B] — exclusive L1 Modified state`,
        padX + counterW + 10,
        y + lineH / 2,
      );
    }

    if (clampedThreads > shownLines) {
      ctx.fillStyle = "#94a3b8";
      ctx.textAlign = "right";
      ctx.font = "500 10px ui-monospace, SFMono-Regular, Menlo, monospace";
      ctx.fillText(
        `+${clampedThreads - shownLines} more isolated 64 B lines`,
        padX + usableW,
        height - 8,
      );
    }
    return;
  }

  // AoS vs. SoA 64-byte cache-line efficiency diagram
  ctx.fillStyle = "#fb923c";
  ctx.textAlign = "left";
  ctx.fillText(
    "BASELINE · AoS (Vec<Entity>, 64 B/entity) — 16 B hot + 48 B cold wasted per cache line (25% util)",
    padX,
    20,
  );

  const aosY = 36;
  const barH = 38;
  const hotW = usableW * 0.25;
  const coldW = usableW - hotW;

  const hotNames = ["pos_x", "vel_x", "weight", "flags"];
  const fieldW = hotW / 4;
  for (let i = 0; i < 4; i += 1) {
    const fx = padX + i * fieldW;
    ctx.fillStyle = "rgba(249, 115, 22, 0.28)";
    ctx.strokeStyle = "#f97316";
    ctx.lineWidth = 1.2;
    ctx.fillRect(fx, aosY, fieldW - 1, barH);
    ctx.strokeRect(fx, aosY, fieldW - 1, barH);
    ctx.fillStyle = "#ffedd5";
    ctx.textAlign = "center";
    ctx.font = "600 9px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(hotNames[i] ?? "", fx + fieldW / 2, aosY + barH / 2);
  }

  ctx.fillStyle = "rgba(100, 116, 139, 0.18)";
  ctx.strokeStyle = "rgba(148, 163, 184, 0.45)";
  ctx.lineWidth = 1;
  ctx.fillRect(padX + hotW + 2, aosY, coldW - 2, barH);
  ctx.strokeRect(padX + hotW + 2, aosY, coldW - 2, barH);
  ctx.fillStyle = "#94a3b8";
  ctx.textAlign = "center";
  ctx.font = "500 10px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.fillText("cold: [u64; 6] — 48 B fetched into L1/L2 but unused", padX + hotW + coldW / 2, aosY + barH / 2);

  ctx.fillStyle = "#94a3b8";
  ctx.textAlign = "left";
  ctx.font = "500 10px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.fillText("16 MiB total streamed across 262,144 entities (1 cache line per entity)", padX, aosY + barH + 16);

  // Optimized SoA: 16 consecutive f32 hot values fill 100% of one 64 B cache line
  const soaLabelY = 114;
  ctx.fillStyle = "#34d399";
  ctx.font = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.fillText(
    "OPTIMIZED · SoA (EntityColumns) — 16 × 4 B contiguous hot floats per 64 B cache line (100% util)",
    padX,
    soaLabelY,
  );

  const soaY = 130;
  const laneW = usableW / 16;
  for (let i = 0; i < 16; i += 1) {
    const lx = padX + i * laneW;
    ctx.fillStyle = i < 8 ? "rgba(16, 185, 129, 0.30)" : "rgba(56, 189, 248, 0.25)";
    ctx.strokeStyle = i < 8 ? "#10b981" : "#38bdf8";
    ctx.lineWidth = 1;
    ctx.fillRect(lx, soaY, laneW - 1, barH);
    ctx.strokeRect(lx, soaY, laneW - 1, barH);
    if (laneW >= 24) {
      ctx.fillStyle = "#ecfdf5";
      ctx.textAlign = "center";
      ctx.font = "600 8.5px ui-monospace, SFMono-Regular, Menlo, monospace";
      ctx.fillText(`e${i}`, lx + laneW / 2, soaY + barH / 2);
    }
  }

  ctx.fillStyle = "#6ee7b7";
  ctx.textAlign = "left";
  ctx.font = "500 10px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.fillText(
    "4 MiB hot columns streamed (4× less memory traffic) • 12 MiB cold column untouched • 8-lane auto-SIMD",
    padX,
    soaY + barH + 16,
  );
}

/**
 * Draws a crisp paired A/B bar chart comparing Baseline vs. Optimized `ns/op` and throughput.
 */
export function drawSympathySpeedupChart(
  canvas: HTMLCanvasElement,
  summary: SympathyRunSummary,
): void {
  const surface = prepareHiDpiCanvas(canvas, 640, 148);
  if (!surface) {
    return;
  }
  const { ctx, width } = surface;
  const padX = 16;
  const labelW = 138;
  const valueW = 148;
  const barAreaW = Math.max(80, width - padX * 2 - labelW - valueW);

  const baseNs = Math.max(1, summary.baseline.ns_per_op_x100);
  const optNs = Math.max(1, summary.optimized.ns_per_op_x100);
  const maxNs = Math.max(baseNs, optNs);

  const rows =
    summary.mode === "false_sharing"
      ? [
          {
            label: "Packed (1 line)",
            nsX100: baseNs,
            ops: summary.baseline.ops_per_sec,
            color: "#fb7185",
          },
          {
            label: "Padded (64 B)",
            nsX100: optNs,
            ops: summary.optimized.ops_per_sec,
            color: "#10b981",
          },
        ]
      : [
          {
            label: "AoS (25% line)",
            nsX100: baseNs,
            ops: summary.baseline.ops_per_sec,
            color: "#f97316",
          },
          {
            label: "SoA (100% line)",
            nsX100: optNs,
            ops: summary.optimized.ops_per_sec,
            color: "#10b981",
          },
        ];

  ctx.textBaseline = "middle";
  ctx.fillStyle = "#94a3b8";
  ctx.textAlign = "left";
  ctx.font = "600 10.5px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.fillText("COST PER OPERATION (LOWER IS FASTER)", padX, 16);

  ctx.fillStyle = "#34d399";
  ctx.textAlign = "right";
  ctx.fillText(`SPEEDUP ${formatSpeedupX100(summary.speedup_x100)}`, width - padX, 16);

  rows.forEach((row, idx) => {
    const y = 40 + idx * 48;
    const barH = 28;
    const ratio = row.nsX100 / maxNs;
    const barW = Math.max(8, Math.round(barAreaW * ratio));

    ctx.fillStyle = "#e2e8f0";
    ctx.textAlign = "left";
    ctx.font = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(row.label, padX, y + barH / 2);

    ctx.fillStyle = "rgba(148, 163, 184, 0.12)";
    ctx.fillRect(padX + labelW, y, barAreaW, barH);

    ctx.fillStyle = row.color;
    ctx.fillRect(padX + labelW, y, barW, barH);

    ctx.fillStyle = "#f8fafc";
    ctx.textAlign = "right";
    ctx.font = "600 10.5px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(
      `${formatNsPerOpX100(row.nsX100)} · ${formatOpsPerSec(row.ops)}`,
      width - padX,
      y + barH / 2,
    );
  });
}
