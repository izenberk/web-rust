//! Typed error definitions for `protocol-schema`.

use thiserror::Error;

/// Fail-closed error taxonomy for wire framing, bounds checking, and `rkyv` verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtocolError {
    /// Wire frame exceeded the compile-time ingress or egress size cap.
    #[error("frame size {actual} exceeds maximum {max} bytes")]
    FrameTooLarge { actual: usize, max: usize },

    /// Envelope protocol version does not match [`crate::PROTOCOL_VERSION`].
    #[error("unsupported protocol version {actual} (expected {expected})")]
    UnsupportedVersion { actual: u16, expected: u16 },

    /// Incoming bytes were not valid UTF-8.
    #[error("incoming frame is not valid UTF-8")]
    InvalidUtf8,

    /// Incoming JSON failed syntax, schema, or `deny_unknown_fields` checks.
    #[error("malformed or unrecognized JSON payload")]
    MalformedJson,

    /// A numeric value or field length violated its compile-time bounds.
    #[error("field `{field}` value {actual} out of bounds [{min}..={max}]")]
    FieldOutOfBounds {
        field: &'static str,
        actual: u64,
        min: u64,
        max: u64,
    },

    /// Latency percentiles failed monotonic ordering (`p50 <= p95 <= p99 <= p999 <= max`).
    #[error("latency percentiles are not monotonically non-decreasing")]
    InvalidLatencyOrder,

    /// `QueueStatusSnapshot` failed cross-field state consistency invariants.
    #[error("queue status snapshot contains contradictory state")]
    InvalidQueueState,

    /// Serialized `rkyv` archive exceeded [`crate::MAX_BENCH_ARCHIVE_BYTES`].
    #[error("archive size {actual} exceeds maximum {max} bytes")]
    ArchiveTooLarge { actual: usize, max: usize },

    /// `rkyv` archive failed alignment, bounds, or UTF-8 bytecheck validation.
    #[error("invalid or corrupted rkyv archive")]
    InvalidArchive,

    /// Underlying JSON or `rkyv` serializer failed unexpectedly.
    #[error("serialization failed")]
    SerializationFailed,
}
