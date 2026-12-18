//! Binary WAL frame encoding, strict decoding, hex formatting, and segment replay.

use protocol_schema::{
    MAX_SAFE_JS_INT, WAL_FRAME_HEADER_BYTES, WAL_MAX_FRAME_BYTES, WAL_MAX_KEY_BYTES,
    WAL_MAX_REPLAY_STEPS, WAL_MAX_VALUE_BYTES, WAL_MIN_KEY_BYTES, WAL_MIN_VALUE_BYTES,
    WalFrameDetail, WalFrameSummary, WalReplayStep, WalReplayStepStatus,
};

use crate::crc32::crc32_ieee;
use crate::error::StorageError;

/// Decoded single frame returned by [`decode_single_frame`] or [`replay_segment_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    pub offset: u32,
    pub frame_len: u16,
    pub crc32: u32,
    pub timestamp_ms: u64,
    pub key: String,
    pub value: String,
}

/// Terminal corruption/truncation summary discovered while replaying a segment buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptTailInfo {
    pub offset: u32,
    pub truncated_bytes: u32,
    pub status: WalReplayStepStatus,
    pub stored_crc32: Option<u32>,
    pub computed_crc32: Option<u32>,
}

/// Complete replay outcome for a single WAL segment byte buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentReplayReport {
    pub frames: Vec<DecodedFrame>,
    pub valid_end_offset: usize,
    pub corrupt: Option<CorruptTailInfo>,
    pub steps: Vec<WalReplayStep>,
}

/// Validates that `bytes` contain canonically trimmed printable ASCII (`0x20..=0x7E`, no
/// leading/trailing `0x20` space) within `min..=max` bytes.
#[must_use]
pub fn is_valid_ascii_slice(bytes: &[u8], min: usize, max: usize) -> bool {
    if bytes.len() < min || bytes.len() > max {
        return false;
    }
    if bytes.first() == Some(&b' ') || bytes.last() == Some(&b' ') {
        return false;
    }
    bytes.iter().all(|&b| (0x20..=0x7E).contains(&b))
}

/// Encodes `(timestamp_ms, key, value)` into the exact Binary WAL frame layout:
/// `[crc32:4 LE][timestamp_ms:8 LE][key_len:2 LE][val_len:4 LE][key:K][value:V]`.
pub fn encode_frame(
    timestamp_ms: u64,
    key: &str,
    value: &str,
) -> Result<(Vec<u8>, u32), StorageError> {
    if timestamp_ms > MAX_SAFE_JS_INT {
        return Err(StorageError::InvalidInput {
            field: "timestamp_ms",
            reason: "exceeds MAX_SAFE_JS_INT",
        });
    }
    let key_bytes = key.as_bytes();
    let val_bytes = value.as_bytes();
    if !is_valid_ascii_slice(key_bytes, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES) {
        return Err(StorageError::InvalidInput {
            field: "key",
            reason: "must be 1..=64 printable ASCII bytes",
        });
    }
    if !is_valid_ascii_slice(val_bytes, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES) {
        return Err(StorageError::InvalidInput {
            field: "value",
            reason: "must be 1..=256 printable ASCII bytes",
        });
    }

    let frame_len = WAL_FRAME_HEADER_BYTES
        .saturating_add(key_bytes.len())
        .saturating_add(val_bytes.len());
    if frame_len > WAL_MAX_FRAME_BYTES {
        return Err(StorageError::InvalidInput {
            field: "frame_len",
            reason: "exceeds WAL_MAX_FRAME_BYTES",
        });
    }

    let key_len_u16 = u16::try_from(key_bytes.len()).map_err(|_| StorageError::InvalidInput {
        field: "key_len",
        reason: "overflows u16",
    })?;
    let val_len_u32 = u32::try_from(val_bytes.len()).map_err(|_| StorageError::InvalidInput {
        field: "val_len",
        reason: "overflows u32",
    })?;

    let mut buf = Vec::with_capacity(frame_len);
    buf.extend_from_slice(&[0u8; 4]); // placeholder for crc32
    buf.extend_from_slice(&timestamp_ms.to_le_bytes());
    buf.extend_from_slice(&key_len_u16.to_le_bytes());
    buf.extend_from_slice(&val_len_u32.to_le_bytes());
    buf.extend_from_slice(key_bytes);
    buf.extend_from_slice(val_bytes);

    let body = buf.get(4..).ok_or(StorageError::InvalidInput {
        field: "frame",
        reason: "missing frame body",
    })?;
    let crc = crc32_ieee(body);
    if let Some(crc_slot) = buf.get_mut(..4) {
        crc_slot.copy_from_slice(&crc.to_le_bytes());
    }

    Ok((buf, crc))
}

/// Decodes and verifies a single exact-sized on-disk WAL frame buffer.
pub fn decode_single_frame(
    segment_id: u32,
    offset: u32,
    raw: &[u8],
) -> Result<DecodedFrame, StorageError> {
    if raw.len() < WAL_FRAME_HEADER_BYTES || raw.len() > WAL_MAX_FRAME_BYTES {
        return Err(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "frame length outside valid bounds",
        });
    }

    let stored_crc = read_u32_le(raw, 0).ok_or(StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "missing crc32 header",
    })?;
    let timestamp_ms = read_u64_le(raw, 4).ok_or(StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "missing timestamp header",
    })?;
    let key_len = usize::from(read_u16_le(raw, 12).ok_or(StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "missing key_len header",
    })?);
    let val_len = usize::try_from(read_u32_le(raw, 14).ok_or(StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "missing val_len header",
    })?)
    .map_err(|_| StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "val_len overflows usize",
    })?;

    if !(WAL_MIN_KEY_BYTES..=WAL_MAX_KEY_BYTES).contains(&key_len)
        || !(WAL_MIN_VALUE_BYTES..=WAL_MAX_VALUE_BYTES).contains(&val_len)
        || timestamp_ms > MAX_SAFE_JS_INT
    {
        return Err(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "header lengths or timestamp out of bounds",
        });
    }

    let expected_len = WAL_FRAME_HEADER_BYTES
        .saturating_add(key_len)
        .saturating_add(val_len);
    if raw.len() != expected_len {
        return Err(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "actual byte count mismatches header lengths",
        });
    }

    let body = raw.get(4..).ok_or(StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "missing crc body",
    })?;
    let computed_crc = crc32_ieee(body);
    if computed_crc != stored_crc {
        return Err(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "crc32 mismatch on disk read",
        });
    }

    let key_end = WAL_FRAME_HEADER_BYTES.saturating_add(key_len);
    let key_bytes =
        raw.get(WAL_FRAME_HEADER_BYTES..key_end)
            .ok_or(StorageError::SegmentCorrupt {
                segment_id,
                offset,
                reason: "missing key bytes",
            })?;
    let val_bytes = raw
        .get(key_end..expected_len)
        .ok_or(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "missing value bytes",
        })?;

    if !is_valid_ascii_slice(key_bytes, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)
        || !is_valid_ascii_slice(val_bytes, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES)
    {
        return Err(StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "non-printable ASCII payload",
        });
    }

    let key = std::str::from_utf8(key_bytes)
        .map_err(|_| StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "invalid UTF-8 key",
        })?
        .to_owned();
    let value = std::str::from_utf8(val_bytes)
        .map_err(|_| StorageError::SegmentCorrupt {
            segment_id,
            offset,
            reason: "invalid UTF-8 value",
        })?
        .to_owned();
    let frame_len = u16::try_from(expected_len).map_err(|_| StorageError::SegmentCorrupt {
        segment_id,
        offset,
        reason: "frame_len overflows u16",
    })?;

    Ok(DecodedFrame {
        offset,
        frame_len,
        crc32: stored_crc,
        timestamp_ms,
        key,
        value,
    })
}

/// Sequentially replays a full WAL segment byte buffer, stopping at the first corrupt or torn frame.
///
/// This exact verifier is shared by real startup boot recovery and isolated fault simulations.
#[must_use]
pub fn replay_segment_bytes(bytes: &[u8]) -> SegmentReplayReport {
    let mut frames = Vec::new();
    let mut all_steps = Vec::new();
    let mut offset: usize = 0;
    let mut frame_index: u16 = 0;
    let mut corrupt: Option<CorruptTailInfo> = None;

    while offset < bytes.len() {
        let Some(rem) = bytes.get(offset..) else {
            break;
        };
        let offset_u32 = u32::try_from(offset).unwrap_or(u32::MAX);
        let truncated_bytes = u32::try_from(rem.len()).unwrap_or(u32::MAX);

        if rem.len() < WAL_FRAME_HEADER_BYTES {
            all_steps.push(WalReplayStep {
                frame_index,
                offset: offset_u32,
                frame_len: u16::try_from(rem.len()).unwrap_or(u16::MAX),
                status: WalReplayStepStatus::TornTail,
                stored_crc32: None,
                computed_crc32: None,
                key: None,
            });
            corrupt = Some(CorruptTailInfo {
                offset: offset_u32,
                truncated_bytes,
                status: WalReplayStepStatus::TornTail,
                stored_crc32: None,
                computed_crc32: None,
            });
            break;
        }

        let stored_crc = read_u32_le(rem, 0).unwrap_or(0);
        let timestamp_ms = read_u64_le(rem, 4).unwrap_or(u64::MAX);
        let key_len = usize::from(read_u16_le(rem, 12).unwrap_or(0));
        let val_len = usize::try_from(read_u32_le(rem, 14).unwrap_or(0)).unwrap_or(usize::MAX);

        if !(WAL_MIN_KEY_BYTES..=WAL_MAX_KEY_BYTES).contains(&key_len)
            || !(WAL_MIN_VALUE_BYTES..=WAL_MAX_VALUE_BYTES).contains(&val_len)
            || timestamp_ms > MAX_SAFE_JS_INT
        {
            all_steps.push(WalReplayStep {
                frame_index,
                offset: offset_u32,
                frame_len: u16::try_from(rem.len().min(WAL_MAX_FRAME_BYTES)).unwrap_or(0),
                status: WalReplayStepStatus::InvalidHeader,
                stored_crc32: Some(stored_crc),
                computed_crc32: None,
                key: None,
            });
            corrupt = Some(CorruptTailInfo {
                offset: offset_u32,
                truncated_bytes,
                status: WalReplayStepStatus::InvalidHeader,
                stored_crc32: Some(stored_crc),
                computed_crc32: None,
            });
            break;
        }

        let frame_len = WAL_FRAME_HEADER_BYTES
            .saturating_add(key_len)
            .saturating_add(val_len);
        if rem.len() < frame_len {
            let preview_key = extract_valid_ascii_key(rem, key_len);
            all_steps.push(WalReplayStep {
                frame_index,
                offset: offset_u32,
                frame_len: u16::try_from(rem.len()).unwrap_or(u16::MAX),
                status: WalReplayStepStatus::TornTail,
                stored_crc32: Some(stored_crc),
                computed_crc32: None,
                key: preview_key,
            });
            corrupt = Some(CorruptTailInfo {
                offset: offset_u32,
                truncated_bytes,
                status: WalReplayStepStatus::TornTail,
                stored_crc32: Some(stored_crc),
                computed_crc32: None,
            });
            break;
        }

        let Some(frame_slice) = rem.get(..frame_len) else {
            break;
        };
        let Some(body) = frame_slice.get(4..) else {
            break;
        };
        let computed_crc = crc32_ieee(body);
        let frame_len_u16 = u16::try_from(frame_len).unwrap_or(u16::MAX);

        if computed_crc != stored_crc {
            let preview_key = extract_valid_ascii_key(frame_slice, key_len);
            all_steps.push(WalReplayStep {
                frame_index,
                offset: offset_u32,
                frame_len: frame_len_u16,
                status: WalReplayStepStatus::CorruptCrc,
                stored_crc32: Some(stored_crc),
                computed_crc32: Some(computed_crc),
                key: preview_key,
            });
            corrupt = Some(CorruptTailInfo {
                offset: offset_u32,
                truncated_bytes,
                status: WalReplayStepStatus::CorruptCrc,
                stored_crc32: Some(stored_crc),
                computed_crc32: Some(computed_crc),
            });
            break;
        }

        let key_end = WAL_FRAME_HEADER_BYTES.saturating_add(key_len);
        let key_bytes = frame_slice.get(WAL_FRAME_HEADER_BYTES..key_end);
        let val_bytes = frame_slice.get(key_end..frame_len);
        let valid_payload = match (key_bytes, val_bytes) {
            (Some(kb), Some(vb)) => {
                is_valid_ascii_slice(kb, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES)
                    && is_valid_ascii_slice(vb, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES)
            }
            _ => false,
        };
        if !valid_payload {
            all_steps.push(WalReplayStep {
                frame_index,
                offset: offset_u32,
                frame_len: frame_len_u16,
                status: WalReplayStepStatus::InvalidHeader,
                stored_crc32: Some(stored_crc),
                computed_crc32: Some(computed_crc),
                key: None,
            });
            corrupt = Some(CorruptTailInfo {
                offset: offset_u32,
                truncated_bytes,
                status: WalReplayStepStatus::InvalidHeader,
                stored_crc32: Some(stored_crc),
                computed_crc32: Some(computed_crc),
            });
            break;
        }

        let key_str = key_bytes
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or_default()
            .to_owned();
        let val_str = val_bytes
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or_default()
            .to_owned();

        all_steps.push(WalReplayStep {
            frame_index,
            offset: offset_u32,
            frame_len: frame_len_u16,
            status: WalReplayStepStatus::Valid,
            stored_crc32: Some(stored_crc),
            computed_crc32: Some(computed_crc),
            key: Some(key_str.clone()),
        });

        frames.push(DecodedFrame {
            offset: offset_u32,
            frame_len: frame_len_u16,
            crc32: stored_crc,
            timestamp_ms,
            key: key_str,
            value: val_str,
        });

        offset = offset.saturating_add(frame_len);
        frame_index = frame_index.saturating_add(1);
    }

    // Keep at most `WAL_MAX_REPLAY_STEPS` trailing steps so the terminal failing step is always visible.
    let steps = if all_steps.len() > WAL_MAX_REPLAY_STEPS {
        let start = all_steps.len().saturating_sub(WAL_MAX_REPLAY_STEPS);
        all_steps.get(start..).unwrap_or_default().to_vec()
    } else {
        all_steps
    };

    SegmentReplayReport {
        frames,
        valid_end_offset: offset,
        corrupt,
        steps,
    }
}

/// Converts raw bytes to a lowercase hex string (`2 * bytes.len()` chars).
#[must_use]
pub fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &b in bytes {
        let hi = usize::from(b >> 4);
        let lo = usize::from(b & 0x0F);
        if let Some(&ch) = HEX.get(hi) {
            out.push(char::from(ch));
        }
        if let Some(&ch) = HEX.get(lo) {
            out.push(char::from(ch));
        }
    }
    out
}

/// Builds a wire [`WalFrameDetail`] from a decoded frame and its exact raw bytes.
#[must_use]
pub fn build_frame_detail(
    seq: u64,
    segment_id: u32,
    frame: &DecodedFrame,
    raw_bytes: &[u8],
) -> WalFrameDetail {
    let key_len = u16::try_from(frame.key.len()).unwrap_or(0);
    let value_len = u16::try_from(frame.value.len()).unwrap_or(0);
    let key_offset = u16::try_from(WAL_FRAME_HEADER_BYTES).unwrap_or(18);
    let value_offset = key_offset.saturating_add(key_len);
    WalFrameDetail {
        summary: WalFrameSummary {
            seq,
            segment_id,
            offset: frame.offset,
            frame_len: frame.frame_len,
            crc32: frame.crc32,
            timestamp_ms: frame.timestamp_ms,
            key: frame.key.clone(),
            value: frame.value.clone(),
        },
        frame_hex: encode_hex_lower(raw_bytes),
        key_offset,
        key_len,
        value_offset,
        value_len,
    }
}

fn extract_valid_ascii_key(frame_slice: &[u8], key_len: usize) -> Option<String> {
    let end = WAL_FRAME_HEADER_BYTES.saturating_add(key_len);
    let kb = frame_slice.get(WAL_FRAME_HEADER_BYTES..end)?;
    if is_valid_ascii_slice(kb, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES) {
        std::str::from_utf8(kb).ok().map(str::to_owned)
    } else {
        None
    }
}

fn read_u16_le(slice: &[u8], start: usize) -> Option<u16> {
    let end = start.checked_add(2)?;
    let bytes: [u8; 2] = slice.get(start..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn read_u32_le(slice: &[u8], start: usize) -> Option<u32> {
    let end = start.checked_add(4)?;
    let bytes: [u8; 4] = slice.get(start..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn read_u64_le(slice: &[u8], start: usize) -> Option<u64> {
    let end = start.checked_add(8)?;
    let bytes: [u8; 8] = slice.get(start..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(bytes))
}
