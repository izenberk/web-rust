//! Typed error taxonomy for the Binary WAL storage engine.

use std::io;

use thiserror::Error;

/// Fail-closed error variants emitted by [`crate::WalEngine`].
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("invalid WAL configuration: {reason}")]
    InvalidConfig { reason: &'static str },

    #[error("invalid WAL input on field `{field}`: {reason}")]
    InvalidInput {
        field: &'static str,
        reason: &'static str,
    },

    #[error("WAL frame seq {seq} not found or already rotated out")]
    NotFound { seq: u64 },

    #[error("WAL segment {segment_id} integrity error at byte offset {offset}: {reason}")]
    SegmentCorrupt {
        segment_id: u32,
        offset: u32,
        reason: &'static str,
    },

    #[error("WAL disk I/O error during {op}: {source}")]
    Io {
        op: &'static str,
        #[source]
        source: io::Error,
    },
}
