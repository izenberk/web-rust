//! Custom Binary WAL & Storage Inspector (`crates/lab-storage`, Module 03).
//!
//! Pure-Rust, zero-`unsafe`, panic-denied append-only Write-Ahead Log featuring:
//! - IEEE 802.3 CRC32 checksummed binary framing (`18`-byte little-endian header)
//! - Fixed `8,192`-bit (`1 KiB`), `5`-hash Bloom filter for `O(1)` negative rejection
//! - Real sequential disk writes + `sync_data()` durability measurements
//! - Oldest-segment ring rotation with full in-memory index and Bloom filter rebuild
//! - Boot-time corrupt/torn-tail truncation and non-destructive isolated fault replay

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod bloom;
pub mod crc32;
pub mod engine;
pub mod error;
pub mod frame;

pub use bloom::BloomFilter;
pub use crc32::crc32_ieee;
pub use engine::{
    MAX_SEGMENT_ID, MIN_INDEX_KEYS, MIN_MAX_SEGMENTS, MIN_SEGMENT_MAX_BYTES, WAL_MAX_INDEX_KEYS,
    WalConfig, WalEngine,
};
pub use error::StorageError;
pub use frame::{
    CorruptTailInfo, DecodedFrame, SegmentReplayReport, build_frame_detail, decode_single_frame,
    encode_frame, encode_hex_lower, is_valid_ascii_slice, replay_segment_bytes,
};
