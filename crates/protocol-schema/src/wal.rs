//! Binary WAL & Storage Inspector (Module 03) wire contracts and strict validation.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::constants::{
    MAX_SAFE_JS_INT, WAL_BLOOM_BITS, WAL_BLOOM_HASHES, WAL_FRAME_HEADER_BYTES, WAL_MAX_FRAME_BYTES,
    WAL_MAX_HEX_CHARS, WAL_MAX_KEY_BYTES, WAL_MAX_REPLAY_STEPS, WAL_MAX_SEGMENTS,
    WAL_MAX_VALUE_BYTES, WAL_MIN_KEY_BYTES, WAL_MIN_VALUE_BYTES, WAL_RECENT_FRAMES_CAP,
    WAL_SEGMENT_MAX_BYTES,
};
use crate::error::ProtocolError;

/// Fault injection mode executed against an isolated active-segment snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum WalFaultKind {
    BitFlipPayload,
    BitFlipHeader,
    TornWriteTail,
}

/// Outcome category for a WAL point lookup (Bloom filter -> index -> disk read).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum WalLookupStatus {
    BloomRejected,
    BloomFalsePositive,
    DiskHit,
}

/// Per-frame verification outcome during a WAL segment replay trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum WalReplayStepStatus {
    Valid,
    CorruptCrc,
    TornTail,
    InvalidHeader,
}

/// Unvalidated client request to append/upsert a `(key, value)` record into the Binary WAL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WalAppendRequest {
    pub key: String,
    pub value: String,
}

/// Unvalidated client request to look up a key via Bloom filter + index + disk verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WalLookupRequest {
    pub key: String,
}

/// Unvalidated client request to inspect the exact raw hex bytes of a WAL frame by sequence number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WalInspectFrameRequest {
    #[ts(type = "number")]
    pub seq: u64,
}

/// Unvalidated client request to simulate a non-destructive WAL corruption & replay cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct WalFaultSimRequest {
    pub fault: WalFaultKind,
    #[ts(type = "number | null")]
    pub target_seq: Option<u64>,
}

/// Bounds- and printable-ASCII-validated WAL append command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedWalAppend {
    key: String,
    value: String,
}

impl ValidatedWalAppend {
    /// Trimmed, printable-ASCII key (`1..=64` bytes).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Trimmed, printable-ASCII value (`1..=256` bytes).
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl TryFrom<WalAppendRequest> for ValidatedWalAppend {
    type Error = ProtocolError;

    fn try_from(req: WalAppendRequest) -> Result<Self, Self::Error> {
        let key = validate_ascii_field("key", &req.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)?;
        let value = validate_ascii_field(
            "value",
            &req.value,
            WAL_MIN_VALUE_BYTES,
            WAL_MAX_VALUE_BYTES,
        )?;
        Ok(Self { key, value })
    }
}

/// Bounds- and printable-ASCII-validated WAL lookup command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedWalLookup {
    key: String,
}

impl ValidatedWalLookup {
    /// Trimmed, printable-ASCII key (`1..=64` bytes).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl TryFrom<WalLookupRequest> for ValidatedWalLookup {
    type Error = ProtocolError;

    fn try_from(req: WalLookupRequest) -> Result<Self, Self::Error> {
        let key = validate_ascii_field("key", &req.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)?;
        Ok(Self { key })
    }
}

/// Bounds-checked WAL frame hex inspection command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedWalInspectFrame {
    seq: u64,
}

impl ValidatedWalInspectFrame {
    /// Sequence number of the frame to inspect (`1..=MAX_SAFE_JS_INT`).
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.seq
    }
}

impl TryFrom<WalInspectFrameRequest> for ValidatedWalInspectFrame {
    type Error = ProtocolError;

    fn try_from(req: WalInspectFrameRequest) -> Result<Self, Self::Error> {
        if req.seq == 0 || req.seq > MAX_SAFE_JS_INT {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "seq",
                actual: req.seq,
                min: 1,
                max: MAX_SAFE_JS_INT,
            });
        }
        Ok(Self { seq: req.seq })
    }
}

/// Bounds-checked isolated fault-injection & WAL replay command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedWalFaultSim {
    fault: WalFaultKind,
    target_seq: Option<u64>,
}

impl ValidatedWalFaultSim {
    /// Selected fault mode.
    #[must_use]
    pub const fn fault(&self) -> WalFaultKind {
        self.fault
    }

    /// Optional target frame sequence number (`1..=MAX_SAFE_JS_INT`).
    #[must_use]
    pub const fn target_seq(&self) -> Option<u64> {
        self.target_seq
    }
}

impl TryFrom<WalFaultSimRequest> for ValidatedWalFaultSim {
    type Error = ProtocolError;

    fn try_from(req: WalFaultSimRequest) -> Result<Self, Self::Error> {
        if let Some(seq) = req.target_seq
            && (seq == 0 || seq > MAX_SAFE_JS_INT)
        {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "target_seq",
                actual: seq,
                min: 1,
                max: MAX_SAFE_JS_INT,
            });
        }
        Ok(Self {
            fault: req.fault,
            target_seq: req.target_seq,
        })
    }
}

/// Compact metadata summary for a single persisted Binary WAL frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalFrameSummary {
    #[ts(type = "number")]
    pub seq: u64,
    pub segment_id: u32,
    pub offset: u32,
    pub frame_len: u16,
    pub crc32: u32,
    #[ts(type = "number")]
    pub timestamp_ms: u64,
    pub key: String,
    pub value: String,
}

/// Live Binary WAL storage state snapshot broadcast to connected `/lab` viewers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalStateSnapshot {
    pub active_segment_id: u32,
    pub active_segment_bytes: u32,
    pub segment_max_bytes: u32,
    pub segment_count: u16,
    pub max_segments: u16,
    pub total_disk_bytes: u32,
    #[ts(type = "number")]
    pub total_frames: u64,
    pub live_keys: u32,
    pub rotation_count: u32,
    pub bloom_bits: u32,
    pub bloom_hashes: u8,
    pub bloom_set_bits: u32,
    /// Estimated Bloom false-positive rate scaled by `10_000` (e.g., `125` == `1.25%`).
    pub bloom_fpr_x10000: u32,
    #[ts(type = "number")]
    pub last_write_us: u64,
    #[ts(type = "number")]
    pub last_fsync_us: u64,
    pub recent_frames: Vec<WalFrameSummary>,
}

/// Full byte-level inspection view of a persisted WAL frame for the Hex Inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalFrameDetail {
    pub summary: WalFrameSummary,
    /// Lowercase hex encoding of exact on-disk frame bytes (`<= 676` chars).
    pub frame_hex: String,
    pub key_offset: u16,
    pub key_len: u16,
    pub value_offset: u16,
    pub value_len: u16,
}

/// Direct outcome returned to the requester after a committed `WalAppend`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalAppendOutcome {
    pub frame: WalFrameDetail,
    #[ts(type = "number")]
    pub write_us: u64,
    #[ts(type = "number")]
    pub fsync_us: u64,
    pub rotated: bool,
    pub evicted_segments: u16,
}

/// Direct outcome returned after probing the Bloom filter, index, and disk segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalLookupOutcome {
    pub key: String,
    pub status: WalLookupStatus,
    pub disk_reads: u8,
    #[ts(type = "number")]
    pub elapsed_us: u64,
    #[ts(type = "number")]
    pub disk_read_us: u64,
    pub bloom_probe_indices: Vec<u16>,
    pub crc_verified: bool,
    pub frame: Option<WalFrameDetail>,
}

/// Single step recorded while replaying a WAL segment during fault simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalReplayStep {
    pub frame_index: u16,
    pub offset: u32,
    pub frame_len: u16,
    pub status: WalReplayStepStatus,
    pub stored_crc32: Option<u32>,
    pub computed_crc32: Option<u32>,
    pub key: Option<String>,
}

/// Direct outcome returned by an isolated non-destructive WAL corruption & replay simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WalFaultSimulation {
    pub fault: WalFaultKind,
    pub segment_id: u32,
    #[ts(type = "number")]
    pub target_seq: u64,
    pub mutated_offset: u32,
    pub byte_before: u8,
    pub byte_after: u8,
    pub bit_index: u8,
    pub total_frames_before: u32,
    pub valid_frames_recovered: u32,
    pub corrupt_offset: u32,
    pub truncated_bytes: u32,
    pub expected_crc32: Option<u32>,
    pub observed_crc32: Option<u32>,
    #[ts(type = "number")]
    pub replay_us: u64,
    pub steps: Vec<WalReplayStep>,
    pub damaged_frame_hex: String,
    pub damaged_rel_offset: Option<u16>,
}

/// Validates that `raw` consists exclusively of printable ASCII (`0x20..=0x7E`) *before*
/// trimming leading/trailing ASCII space (`0x20`), and that the trimmed result lies within
/// `min..=max` bytes. Rejects control whitespace (`\t`, `\n`, `\r`) and Unicode whitespace.
pub fn validate_ascii_field(
    field: &'static str,
    raw: &str,
    min: usize,
    max: usize,
) -> Result<String, ProtocolError> {
    if !raw.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: 0,
            min: 0x20,
            max: 0x7E,
        });
    }
    let trimmed = raw.trim_matches(' ');
    if trimmed.len() < min || trimmed.len() > max {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: trimmed.len() as u64,
            min: min as u64,
            max: max as u64,
        });
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn validate_wal_snapshot(s: &WalStateSnapshot) -> Result<(), ProtocolError> {
    check_safe_u64("total_frames", s.total_frames)?;
    check_safe_u64("last_write_us", s.last_write_us)?;
    check_safe_u64("last_fsync_us", s.last_fsync_us)?;
    if s.segment_max_bytes == 0 || s.segment_max_bytes > WAL_SEGMENT_MAX_BYTES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "segment_max_bytes",
            actual: u64::from(s.segment_max_bytes),
            min: 1,
            max: u64::from(WAL_SEGMENT_MAX_BYTES),
        });
    }
    if s.max_segments == 0 || s.max_segments > WAL_MAX_SEGMENTS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "max_segments",
            actual: u64::from(s.max_segments),
            min: 1,
            max: u64::from(WAL_MAX_SEGMENTS),
        });
    }
    if s.bloom_bits != WAL_BLOOM_BITS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bloom_bits",
            actual: u64::from(s.bloom_bits),
            min: u64::from(WAL_BLOOM_BITS),
            max: u64::from(WAL_BLOOM_BITS),
        });
    }
    if s.bloom_hashes != WAL_BLOOM_HASHES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bloom_hashes",
            actual: u64::from(s.bloom_hashes),
            min: u64::from(WAL_BLOOM_HASHES),
            max: u64::from(WAL_BLOOM_HASHES),
        });
    }
    if s.bloom_set_bits > WAL_BLOOM_BITS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bloom_set_bits",
            actual: u64::from(s.bloom_set_bits),
            min: 0,
            max: u64::from(WAL_BLOOM_BITS),
        });
    }
    if s.bloom_fpr_x10000 > 10_000 {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bloom_fpr_x10000",
            actual: u64::from(s.bloom_fpr_x10000),
            min: 0,
            max: 10_000,
        });
    }
    if s.recent_frames.len() > WAL_RECENT_FRAMES_CAP {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "recent_frames",
            actual: s.recent_frames.len() as u64,
            min: 0,
            max: WAL_RECENT_FRAMES_CAP as u64,
        });
    }
    for frame in &s.recent_frames {
        validate_wal_frame_summary(frame)?;
    }
    Ok(())
}

pub(crate) fn validate_wal_frame_summary(f: &WalFrameSummary) -> Result<(), ProtocolError> {
    if f.seq == 0 || f.seq > MAX_SAFE_JS_INT {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "seq",
            actual: f.seq,
            min: 1,
            max: MAX_SAFE_JS_INT,
        });
    }
    check_safe_u64("timestamp_ms", f.timestamp_ms)?;
    let min_frame_len = WAL_FRAME_HEADER_BYTES + WAL_MIN_KEY_BYTES + WAL_MIN_VALUE_BYTES;
    if usize::from(f.frame_len) < min_frame_len || usize::from(f.frame_len) > WAL_MAX_FRAME_BYTES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "frame_len",
            actual: u64::from(f.frame_len),
            min: min_frame_len as u64,
            max: WAL_MAX_FRAME_BYTES as u64,
        });
    }
    let key = validate_ascii_field("key", &f.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)?;
    let val = validate_ascii_field("value", &f.value, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES)?;
    if key != f.key || val != f.value {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "key",
            actual: 0,
            min: 1,
            max: WAL_MAX_KEY_BYTES as u64,
        });
    }
    let expected_len = WAL_FRAME_HEADER_BYTES + key.len() + val.len();
    if usize::from(f.frame_len) != expected_len {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "frame_len",
            actual: u64::from(f.frame_len),
            min: expected_len as u64,
            max: expected_len as u64,
        });
    }
    Ok(())
}

pub(crate) fn validate_wal_frame_detail(d: &WalFrameDetail) -> Result<(), ProtocolError> {
    validate_wal_frame_summary(&d.summary)?;
    let expected_hex_len = usize::from(d.summary.frame_len).saturating_mul(2);
    if d.frame_hex.len() != expected_hex_len
        || d.frame_hex.len() > WAL_MAX_HEX_CHARS
        || !d.frame_hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "frame_hex",
            actual: d.frame_hex.len() as u64,
            min: expected_hex_len as u64,
            max: expected_hex_len as u64,
        });
    }
    let expected_key_offset = u16::try_from(WAL_FRAME_HEADER_BYTES).unwrap_or(18);
    let expected_key_len = u16::try_from(d.summary.key.len()).unwrap_or(0);
    let expected_val_offset = expected_key_offset.saturating_add(expected_key_len);
    let expected_val_len = u16::try_from(d.summary.value.len()).unwrap_or(0);
    if d.key_offset != expected_key_offset
        || d.key_len != expected_key_len
        || d.value_offset != expected_val_offset
        || d.value_len != expected_val_len
    {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "frame_offsets",
            actual: u64::from(d.key_offset),
            min: u64::from(expected_key_offset),
            max: u64::from(expected_val_offset),
        });
    }
    Ok(())
}

pub(crate) fn validate_wal_append_outcome(a: &WalAppendOutcome) -> Result<(), ProtocolError> {
    validate_wal_frame_detail(&a.frame)?;
    check_safe_u64("write_us", a.write_us)?;
    check_safe_u64("fsync_us", a.fsync_us)?;
    Ok(())
}

pub(crate) fn validate_wal_lookup_outcome(l: &WalLookupOutcome) -> Result<(), ProtocolError> {
    let _ = validate_ascii_field("key", &l.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)?;
    check_safe_u64("elapsed_us", l.elapsed_us)?;
    check_safe_u64("disk_read_us", l.disk_read_us)?;
    if l.bloom_probe_indices.len() != usize::from(WAL_BLOOM_HASHES) {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bloom_probe_indices",
            actual: l.bloom_probe_indices.len() as u64,
            min: u64::from(WAL_BLOOM_HASHES),
            max: u64::from(WAL_BLOOM_HASHES),
        });
    }
    for &idx in &l.bloom_probe_indices {
        if u32::from(idx) >= WAL_BLOOM_BITS {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "bloom_probe_index",
                actual: u64::from(idx),
                min: 0,
                max: u64::from(WAL_BLOOM_BITS - 1),
            });
        }
    }
    if let Some(frame) = &l.frame {
        validate_wal_frame_detail(frame)?;
    }
    Ok(())
}

pub(crate) fn validate_wal_fault_sim(sim: &WalFaultSimulation) -> Result<(), ProtocolError> {
    check_safe_u64("target_seq", sim.target_seq)?;
    check_safe_u64("replay_us", sim.replay_us)?;
    if sim.bit_index >= 8 {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "bit_index",
            actual: u64::from(sim.bit_index),
            min: 0,
            max: 7,
        });
    }
    if sim.steps.len() > WAL_MAX_REPLAY_STEPS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "steps",
            actual: sim.steps.len() as u64,
            min: 0,
            max: WAL_MAX_REPLAY_STEPS as u64,
        });
    }
    if sim.damaged_frame_hex.len() > WAL_MAX_HEX_CHARS
        || !sim.damaged_frame_hex.len().is_multiple_of(2)
        || !sim.damaged_frame_hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "damaged_frame_hex",
            actual: sim.damaged_frame_hex.len() as u64,
            min: 0,
            max: WAL_MAX_HEX_CHARS as u64,
        });
    }
    for step in &sim.steps {
        if let Some(key) = &step.key {
            let _ = validate_ascii_field("step.key", key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)?;
        }
    }
    Ok(())
}

fn check_safe_u64(field: &'static str, value: u64) -> Result<(), ProtocolError> {
    if value > MAX_SAFE_JS_INT {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: value,
            min: 0,
            max: MAX_SAFE_JS_INT,
        });
    }
    Ok(())
}
