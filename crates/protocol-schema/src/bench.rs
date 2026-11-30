//! Internal zero-copy `rkyv` benchmark payload contract for the Load Arena.

use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_BENCH_ARCHIVE_BYTES, MAX_BENCH_DATA_BYTES, MAX_BENCH_TAG_BYTES, MAX_BENCH_TAGS,
};
use crate::error::ProtocolError;

/// Benchmark payload shared between the JSON and zero-copy `rkyv` Load Arena modes.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub struct BenchPayload {
    pub id: u64,
    pub ts_ns: u64,
    pub flags: u32,
    pub tags: Vec<String>,
    pub data: Vec<u8>,
}

/// Validates all collection and byte-length bounds on a [`BenchPayload`].
pub fn validate_bench_payload(payload: &BenchPayload) -> Result<(), ProtocolError> {
    if payload.tags.len() > MAX_BENCH_TAGS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "tags",
            actual: payload.tags.len() as u64,
            min: 0,
            max: MAX_BENCH_TAGS as u64,
        });
    }

    for tag in &payload.tags {
        if tag.len() > MAX_BENCH_TAG_BYTES {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "tag",
                actual: tag.len() as u64,
                min: 0,
                max: MAX_BENCH_TAG_BYTES as u64,
            });
        }
    }

    if payload.data.len() > MAX_BENCH_DATA_BYTES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "data",
            actual: payload.data.len() as u64,
            min: 0,
            max: MAX_BENCH_DATA_BYTES as u64,
        });
    }

    Ok(())
}

/// Validates and archives a [`BenchPayload`] into an aligned `rkyv` byte buffer.
pub fn archive_bench_payload(payload: &BenchPayload) -> Result<AlignedVec, ProtocolError> {
    validate_bench_payload(payload)?;

    let buf =
        rkyv::to_bytes::<RkyvError>(payload).map_err(|_| ProtocolError::SerializationFailed)?;

    if buf.len() > MAX_BENCH_ARCHIVE_BYTES {
        return Err(ProtocolError::ArchiveTooLarge {
            actual: buf.len(),
            max: MAX_BENCH_ARCHIVE_BYTES,
        });
    }

    Ok(buf)
}

/// Validates length, alignment, pointer bounds, and UTF-8 in place, returning a
/// zero-copy borrowed view into `bytes`.
pub fn access_bench_payload(bytes: &[u8]) -> Result<&ArchivedBenchPayload, ProtocolError> {
    if bytes.len() > MAX_BENCH_ARCHIVE_BYTES {
        return Err(ProtocolError::ArchiveTooLarge {
            actual: bytes.len(),
            max: MAX_BENCH_ARCHIVE_BYTES,
        });
    }

    rkyv::access::<ArchivedBenchPayload, RkyvError>(bytes)
        .map_err(|_| ProtocolError::InvalidArchive)
}
