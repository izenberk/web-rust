import { describe, expect, it } from "vitest";
import {
  computeSeriesRange,
  formatBytes,
  formatLatencyUs,
  formatOpsPerSec,
  formatRatio,
  formatSignedBytes,
  formatUptimeMs,
} from "../charts/scale";

describe("Chart scale and telemetry formatters", () => {
  it("computes safe non-degenerate ranges for empty, flat, negative, and non-finite series", () => {
    expect(computeSeriesRange([])).toEqual({ min: 0, max: 1 });
    expect(computeSeriesRange([0, 0, 0])).toEqual({ min: 0, max: 1 });
    expect(computeSeriesRange([12, 48, 25], false)).toEqual({ min: 12, max: 48 });
    expect(computeSeriesRange([12, 48, 25], true)).toEqual({ min: 0, max: 48 });
    expect(computeSeriesRange([-5, -10], true)).toEqual({ min: -10, max: 0 });
    expect(computeSeriesRange([Number.NaN, Number.POSITIVE_INFINITY], false)).toEqual({
      min: 0,
      max: 1,
    });
  });

  it("formats throughput and latency ratios without label inversion or division by zero", () => {
    expect(formatRatio(4.0, false)).toBe("4.00x faster (+300.0%)");
    expect(formatRatio(1.0, false)).toBe("1.00x (+0.0%)");
    expect(formatRatio(0.25, false)).toBe("4.00x slower (-75.0%)");
    expect(formatRatio(0, false)).toBe("0.00x (-100.0%)");
    expect(formatRatio(0.1, true)).toBe("0.10x (-90.0%)");
    expect(formatRatio(2.5, true)).toBe("2.50x (+150.0%)");
    expect(formatRatio(null, false)).toBe("n/a");
    expect(formatRatio(Number.NaN, false)).toBe("n/a");
    expect(formatRatio(-1, false)).toBe("n/a");
  });

  it("formats bytes, signed deltas, ops/sec, latencies, and uptime cleanly", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KiB");
    expect(formatBytes(3 * 1024 * 1024)).toBe("3.00 MiB");
    expect(formatSignedBytes(1024)).toBe("+1.0 KiB");
    expect(formatSignedBytes(-1024)).toBe("-1.0 KiB");

    expect(formatOpsPerSec(420)).toBe("420/s");
    expect(formatOpsPerSec(15_400)).toBe("15.4k/s");
    expect(formatOpsPerSec(2_500_000)).toBe("2.50M/s");

    expect(formatLatencyUs(42)).toBe("42 µs");
    expect(formatLatencyUs(1_500)).toBe("1.50 ms");
    expect(formatLatencyUs(1_250_000)).toBe("1.25 s");

    expect(formatUptimeMs(3_661_000)).toBe("01:01:01");
    expect(formatUptimeMs(90_061_000)).toBe("1d 01:01:01");
  });
});
