/**
 * Pure formatting and axis-scaling helpers for Mission Control HUD & charts.
 */

export interface SeriesRange {
  readonly min: number;
  readonly max: number;
}

export function computeSeriesRange(values: readonly number[], includeZero = true): SeriesRange {
  if (values.length === 0) {
    return { min: 0, max: 1 };
  }
  let min = includeZero ? 0 : Number.POSITIVE_INFINITY;
  let max = includeZero ? 0 : Number.NEGATIVE_INFINITY;
  for (const v of values) {
    if (!Number.isFinite(v)) {
      continue;
    }
    if (v < min) {
      min = v;
    }
    if (v > max) {
      max = v;
    }
  }
  if (!Number.isFinite(min) || !Number.isFinite(max)) {
    return { min: 0, max: 1 };
  }
  if (max <= min) {
    return { min, max: min + 1 };
  }
  return { min, max };
}

export function formatRatio(ratio: number | null, lowerIsBetter: boolean): string {
  if (ratio === null || !Number.isFinite(ratio) || ratio < 0) {
    return "n/a";
  }
  const pct = (ratio - 1) * 100;
  const sign = pct >= 0 ? "+" : "";
  if (lowerIsBetter) {
    return `${ratio.toFixed(2)}x (${sign}${pct.toFixed(1)}%)`;
  }
  if (ratio === 0) {
    return "0.00x (-100.0%)";
  }
  if (ratio > 1) {
    return `${ratio.toFixed(2)}x faster (${sign}${pct.toFixed(1)}%)`;
  }
  if (ratio === 1) {
    return "1.00x (+0.0%)";
  }
  return `${(1 / ratio).toFixed(2)}x slower (${pct.toFixed(1)}%)`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes)) {
    return "N/A";
  }
  const abs = Math.abs(bytes);
  const sign = bytes < 0 ? "-" : "";
  if (abs < 1024) {
    return `${sign}${Math.round(abs)} B`;
  }
  if (abs < 1024 * 1024) {
    return `${sign}${(abs / 1024).toFixed(1)} KiB`;
  }
  if (abs < 1024 * 1024 * 1024) {
    return `${sign}${(abs / (1024 * 1024)).toFixed(2)} MiB`;
  }
  return `${sign}${(abs / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
}

export function formatSignedBytes(delta: number): string {
  if (!Number.isFinite(delta)) {
    return "N/A";
  }
  if (delta > 0) {
    return `+${formatBytes(delta)}`;
  }
  return formatBytes(delta);
}

export function formatOpsPerSec(ops: number): string {
  if (!Number.isFinite(ops)) {
    return "0";
  }
  if (ops >= 1_000_000) {
    return `${(ops / 1_000_000).toFixed(2)}M/s`;
  }
  if (ops >= 1_000) {
    return `${(ops / 1_000).toFixed(1)}k/s`;
  }
  return `${Math.round(ops)}/s`;
}

export function formatCount(n: number): string {
  if (!Number.isFinite(n)) {
    return "0";
  }
  return Math.round(n).toLocaleString("en-US");
}

export function formatLatencyUs(us: number): string {
  if (!Number.isFinite(us)) {
    return "0 µs";
  }
  if (us >= 1_000_000) {
    return `${(us / 1_000_000).toFixed(2)} s`;
  }
  if (us >= 1_000) {
    return `${(us / 1_000).toFixed(2)} ms`;
  }
  return `${Math.round(us)} µs`;
}

export function formatUptimeMs(uptimeMs: number): string {
  if (!Number.isFinite(uptimeMs) || uptimeMs < 0) {
    return "00:00:00";
  }
  const totalSec = Math.floor(uptimeMs / 1000);
  const days = Math.floor(totalSec / 86_400);
  const hours = Math.floor((totalSec % 86_400) / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  const hh = String(hours).padStart(2, "0");
  const mm = String(mins).padStart(2, "0");
  const ss = String(secs).padStart(2, "0");
  return days > 0 ? `${days}d ${hh}:${mm}:${ss}` : `${hh}:${mm}:${ss}`;
}

export function formatTraceTsUs(tsUs: number): string {
  if (!Number.isFinite(tsUs) || tsUs < 0) {
    return "0.000s";
  }
  const sec = tsUs / 1_000_000;
  return `${sec.toFixed(3)}s`;
}

export function formatModeLabel(mode: string): string {
  switch (mode) {
    case "contention_mutex":
      return "Contention: std::sync::Mutex";
    case "contention_rw_lock":
      return "Contention: std::sync::RwLock";
    case "contention_lock_free":
      return "Contention: Lock-Free Sharded Atomic";
    case "serialization_json":
      return "Serialization: serde_json";
    case "serialization_rkyv":
      return "Serialization: rkyv Zero-Copy";
    default:
      return mode;
  }
}

export function formatModeShort(mode: string): string {
  switch (mode) {
    case "contention_mutex":
      return "Mutex";
    case "contention_rw_lock":
      return "RwLock";
    case "contention_lock_free":
      return "Lock-Free";
    case "serialization_json":
      return "serde_json";
    case "serialization_rkyv":
      return "rkyv";
    default:
      return mode;
  }
}

export function formatSympathyModeLabel(mode: string): string {
  switch (mode) {
    case "false_sharing":
      return "False Sharing (Packed vs. 64 B Padded)";
    case "aos_vs_soa":
      return "Memory Layout (AoS vs. SoA 64 B Stride)";
    default:
      return mode;
  }
}

export function formatSympathyModeShort(mode: string): string {
  switch (mode) {
    case "false_sharing":
      return "Sympathy: False Sharing";
    case "aos_vs_soa":
      return "Sympathy: AoS vs. SoA";
    default:
      return mode;
  }
}

export function formatNsPerOpX100(nsPerOpX100: number): string {
  if (!Number.isFinite(nsPerOpX100) || nsPerOpX100 <= 0) {
    return "0.00 ns/op";
  }
  return `${(nsPerOpX100 / 100).toFixed(2)} ns/op`;
}

export function formatSpeedupX100(speedupX100: number): string {
  if (!Number.isFinite(speedupX100) || speedupX100 <= 0) {
    return "0.00x";
  }
  return `${(speedupX100 / 100).toFixed(2)}x`;
}
