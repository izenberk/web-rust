//! Fixed-memory HDR histogram helpers and monotonic percentile extraction.

use hdrhistogram::Histogram;
use protocol_schema::{LatencyPercentilesUs, MAX_SAFE_JS_INT};

use crate::error::LoadTestError;
use crate::{HIST_MAX_LATENCY_US, HIST_SIGFIG};

/// Creates a fixed-capacity HDR histogram (`auto_resize = false`) covering `0..=HIST_MAX_LATENCY_US`.
pub(crate) fn new_fixed_histogram() -> Result<Histogram<u64>, LoadTestError> {
    Histogram::<u64>::new_with_bounds(1, HIST_MAX_LATENCY_US, HIST_SIGFIG)
        .map_err(|_| LoadTestError::HistogramInitFailed)
}

/// Extracts strictly monotonic tail-latency percentiles (`p50 <= p95 <= p99 <= p999 <= max`)
/// in microseconds from an HDR histogram.
///
/// Quantile reads are clamped to `raw_max` so HDR bucket-edge quantization can never violate
/// `protocol_schema::validate_server_envelope` ordering invariants.
#[must_use]
pub fn extract_percentiles(hist: &Histogram<u64>) -> LatencyPercentilesUs {
    if hist.is_empty() {
        return LatencyPercentilesUs {
            p50_us: 0,
            p95_us: 0,
            p99_us: 0,
            p999_us: 0,
            max_us: 0,
        };
    }

    let raw_max = hist.max().min(HIST_MAX_LATENCY_US).min(MAX_SAFE_JS_INT);
    let p50_us = hist.value_at_quantile(0.50).min(raw_max);
    let p95_us = hist.value_at_quantile(0.95).clamp(p50_us, raw_max);
    let p99_us = hist.value_at_quantile(0.99).clamp(p95_us, raw_max);
    let p999_us = hist.value_at_quantile(0.999).clamp(p99_us, raw_max);

    LatencyPercentilesUs {
        p50_us,
        p95_us,
        p99_us,
        p999_us,
        max_us: raw_max,
    }
}

/// Computes throughput in operations per second, returning `0` when `elapsed_ms == 0`
/// and clamping cleanly to `MAX_SAFE_JS_INT`.
#[must_use]
pub(crate) fn compute_ops_per_sec(total_ops: u64, elapsed_ms: u32) -> u64 {
    if elapsed_ms == 0 {
        return 0;
    }
    let scaled = (u128::from(total_ops) * 1_000) / u128::from(elapsed_ms);
    scaled.min(u128::from(MAX_SAFE_JS_INT)) as u64
}
