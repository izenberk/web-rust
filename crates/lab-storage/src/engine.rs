//! Disk-backed append-only Binary WAL engine with Bloom filter, segment rotation,
//! boot corrupt-tail recovery, and isolated snapshot fault simulation.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use protocol_schema::{
    MAX_SAFE_JS_INT, ValidatedWalAppend, ValidatedWalFaultSim, ValidatedWalLookup, WAL_BLOOM_BITS,
    WAL_BLOOM_HASHES, WAL_FRAME_HEADER_BYTES, WAL_MAX_FRAME_BYTES, WAL_MAX_SEGMENTS,
    WAL_RECENT_FRAMES_CAP, WAL_SEGMENT_MAX_BYTES, WalAppendOutcome, WalFaultKind,
    WalFaultSimulation, WalFrameDetail, WalFrameSummary, WalLookupOutcome, WalLookupStatus,
    WalStateSnapshot,
};

use crate::bloom::BloomFilter;
use crate::error::StorageError;
use crate::frame::{
    DecodedFrame, build_frame_detail, decode_single_frame, encode_frame, encode_hex_lower,
    replay_segment_bytes,
};

/// Minimum permitted segment capacity (`1 KiB`, supports fast rotation tests).
pub const MIN_SEGMENT_MAX_BYTES: u32 = 1_024;
/// Minimum permitted retained segment ring size.
pub const MIN_MAX_SEGMENTS: u16 = 2;
/// Hard ceiling on live indexed keys kept in RAM.
pub const WAL_MAX_INDEX_KEYS: u32 = 4_096;
/// Minimum permitted live index key cap.
pub const MIN_INDEX_KEYS: u32 = 16;
/// Maximum 8-digit monotonic segment ID (`wal-99999999.log`).
pub const MAX_SEGMENT_ID: u32 = 99_999_999;

/// Deterministic inaugural records persisted when opening an empty WAL directory.
const SEED_RECORDS: [(&str, &str); 4] = [
    (
        "arch:runtime",
        "Dual Tokio runtimes isolate rt-control SSR from rt-workload WAL fsync",
    ),
    (
        "wal:framing",
        "18B LE header: crc32(4) + ts_ms(8) + key_len(2) + val_len(4) + payload",
    ),
    (
        "bloom:filter",
        "8192-bit 5-hash Bloom filter rejects absent keys in O(1) with 0 disk reads",
    ),
    (
        "fault:recovery",
        "Isolated snapshot bit-flip & torn-tail replay validates CRC32 safely",
    ),
];

/// Validated runtime configuration for [`WalEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalConfig {
    /// Directory holding `wal-XXXXXXXX.log` segment files.
    pub data_dir: PathBuf,
    /// Maximum size in bytes of a single segment file (`1_024..=262_144`).
    pub segment_max_bytes: u32,
    /// Maximum number of retained segment files (`2..=8`).
    pub max_segments: u16,
    /// Hard cap on live in-memory indexed keys (`16..=4_096`).
    pub max_index_keys: u32,
}

impl WalConfig {
    /// Creates a production-default configuration rooted at `data_dir`.
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            segment_max_bytes: WAL_SEGMENT_MAX_BYTES,
            max_segments: WAL_MAX_SEGMENTS,
            max_index_keys: WAL_MAX_INDEX_KEYS,
        }
    }

    /// Validates that every numeric bound lies inside compile-time safety ceilings.
    pub fn validate(&self) -> Result<(), StorageError> {
        if self.data_dir.as_os_str().is_empty() {
            return Err(StorageError::InvalidConfig {
                reason: "data_dir must not be empty",
            });
        }
        if !(MIN_SEGMENT_MAX_BYTES..=WAL_SEGMENT_MAX_BYTES).contains(&self.segment_max_bytes) {
            return Err(StorageError::InvalidConfig {
                reason: "segment_max_bytes out of bounds (1024..=262144)",
            });
        }
        if !(MIN_MAX_SEGMENTS..=WAL_MAX_SEGMENTS).contains(&self.max_segments) {
            return Err(StorageError::InvalidConfig {
                reason: "max_segments out of bounds (2..=8)",
            });
        }
        if !(MIN_INDEX_KEYS..=WAL_MAX_INDEX_KEYS).contains(&self.max_index_keys) {
            return Err(StorageError::InvalidConfig {
                reason: "max_index_keys out of bounds (16..=4096)",
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct SegmentMeta {
    path: PathBuf,
    bytes: u32,
    frame_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecordLocation {
    seq: u64,
    segment_id: u32,
    offset: u32,
    frame_len: u16,
}

/// Disk-backed single-writer Binary WAL storage engine.
pub struct WalEngine {
    config: WalConfig,
    segments: BTreeMap<u32, SegmentMeta>,
    active_segment_id: u32,
    active_file: File,
    index: HashMap<String, RecordLocation>,
    seq_locations: HashMap<u64, RecordLocation>,
    recent_frames: VecDeque<WalFrameSummary>,
    bloom: BloomFilter,
    next_seq: u64,
    total_frames: u64,
    rotation_count: u32,
    last_write_us: u64,
    last_fsync_us: u64,
    boot_truncated_bytes: u64,
}

impl WalEngine {
    /// Opens (or creates and seeds) a Binary WAL directory, replaying existing segments and
    /// truncating any trailing corrupt or torn frames cleanly.
    pub fn open(config: WalConfig) -> Result<Self, StorageError> {
        config.validate()?;
        fs::create_dir_all(&config.data_dir).map_err(|source| StorageError::Io {
            op: "create_dir_all",
            source,
        })?;

        let mut discovered = discover_segments(&config.data_dir)?;

        // Enforce max_segments cap on boot by pruning oldest excess segments.
        while discovered.len() > usize::from(config.max_segments) {
            if let Some((_, oldest_path)) = discovered.pop_first() {
                remove_segment_file(&oldest_path)?;
            }
        }

        let mut segments: BTreeMap<u32, SegmentMeta> = BTreeMap::new();
        let mut index: HashMap<String, RecordLocation> = HashMap::new();
        let mut seq_locations: HashMap<u64, RecordLocation> = HashMap::new();
        let mut recent_frames: VecDeque<WalFrameSummary> =
            VecDeque::with_capacity(WAL_RECENT_FRAMES_CAP);
        let mut bloom = BloomFilter::new();
        let mut next_seq: u64 = 1;
        let mut total_frames: u64 = 0;
        let mut boot_truncated_bytes: u64 = 0;
        let max_keys = usize::try_from(config.max_index_keys).unwrap_or(0);
        let single_segment_boot = discovered.len() == 1;

        for (seg_id, path) in discovered {
            let (raw, oversized_tail) = read_segment_capped(
                &path,
                usize::try_from(config.segment_max_bytes).unwrap_or(0),
            )?;
            let report = replay_segment_bytes(&raw);
            let mut valid_end = report.valid_end_offset;
            let mut truncated_for_key_cap = false;
            let mut kept_frames: u32 = 0;

            for decoded in report.frames {
                if single_segment_boot
                    && !index.contains_key(&decoded.key)
                    && index.len() >= max_keys
                {
                    valid_end = usize::try_from(decoded.offset).unwrap_or(valid_end);
                    truncated_for_key_cap = true;
                    break;
                }
                let seq = next_seq;
                next_seq = next_seq.saturating_add(1);
                total_frames = total_frames.saturating_add(1);
                kept_frames = kept_frames.saturating_add(1);

                let loc = RecordLocation {
                    seq,
                    segment_id: seg_id,
                    offset: decoded.offset,
                    frame_len: decoded.frame_len,
                };
                bloom.insert(decoded.key.as_bytes());
                index.insert(decoded.key.clone(), loc);
                seq_locations.insert(seq, loc);
                push_recent_frame(&mut recent_frames, seg_id, seq, &decoded);
            }

            if report.corrupt.is_some() || oversized_tail > 0 || truncated_for_key_cap {
                let valid_end_u64 = u64::try_from(valid_end).unwrap_or(0);
                let file = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&path)
                    .map_err(|source| StorageError::Io {
                        op: "open_for_truncate",
                        source,
                    })?;
                file.set_len(valid_end_u64)
                    .map_err(|source| StorageError::Io {
                        op: "truncate_corrupt_tail",
                        source,
                    })?;
                file.sync_all().map_err(|source| StorageError::Io {
                    op: "sync_truncated_segment",
                    source,
                })?;
                let seg_trunc = raw
                    .len()
                    .saturating_sub(valid_end)
                    .saturating_add(oversized_tail);
                boot_truncated_bytes = boot_truncated_bytes.saturating_add(seg_trunc as u64);
            }

            segments.insert(
                seg_id,
                SegmentMeta {
                    path,
                    bytes: u32::try_from(valid_end).unwrap_or(u32::MAX),
                    frame_count: kept_frames,
                },
            );
        }

        let (active_segment_id, active_file) =
            if let Some((&last_id, meta)) = segments.iter().last() {
                let file = open_segment_rw(&meta.path)?;
                (last_id, file)
            } else {
                let seg_id = 1u32;
                let path = segment_path(&config.data_dir, seg_id);
                let file = open_segment_rw(&path)?;
                segments.insert(
                    seg_id,
                    SegmentMeta {
                        path,
                        bytes: 0,
                        frame_count: 0,
                    },
                );
                (seg_id, file)
            };

        let mut engine = Self {
            config,
            segments,
            active_segment_id,
            active_file,
            index,
            seq_locations,
            recent_frames,
            bloom,
            next_seq,
            total_frames,
            rotation_count: 0,
            last_write_us: 0,
            last_fsync_us: 0,
            boot_truncated_bytes,
        };

        // Enforce max_index_keys across multi-segment boots by evicting oldest non-active segments.
        if engine.index.len() > max_keys {
            let _ = engine.evict_excess_segments()?;
        }

        // Seed deterministic inaugural records when starting from an empty WAL directory.
        if engine.total_frames == 0 {
            let base_ts = now_unix_ms();
            for (idx, (k, v)) in SEED_RECORDS.iter().enumerate() {
                let req = ValidatedWalAppend::try_from(protocol_schema::WalAppendRequest {
                    key: (*k).to_owned(),
                    value: (*v).to_owned(),
                })
                .map_err(|_| StorageError::InvalidConfig {
                    reason: "seed record failed validation",
                })?;
                let _ = engine.append(&req, base_ts.saturating_add(idx as u64))?;
            }
        }

        Ok(engine)
    }

    /// Bytes truncated across all segments during startup crash-recovery replay.
    #[must_use]
    pub const fn boot_truncated_bytes(&self) -> u64 {
        self.boot_truncated_bytes
    }

    /// Produces a bounded [`WalStateSnapshot`] safe to broadcast over WebSocket.
    #[must_use]
    pub fn snapshot(&self) -> WalStateSnapshot {
        let active_segment_bytes = self
            .segments
            .get(&self.active_segment_id)
            .map_or(0, |s| s.bytes);
        let total_disk_bytes: u32 = self
            .segments
            .values()
            .fold(0u32, |acc, s| acc.saturating_add(s.bytes));
        let recent_frames: Vec<WalFrameSummary> =
            self.recent_frames.iter().rev().cloned().collect();

        WalStateSnapshot {
            active_segment_id: self.active_segment_id,
            active_segment_bytes,
            segment_max_bytes: self.config.segment_max_bytes,
            segment_count: u16::try_from(self.segments.len()).unwrap_or(u16::MAX),
            max_segments: self.config.max_segments,
            total_disk_bytes,
            total_frames: self.total_frames.min(MAX_SAFE_JS_INT),
            live_keys: u32::try_from(self.index.len()).unwrap_or(u32::MAX),
            rotation_count: self.rotation_count,
            bloom_bits: WAL_BLOOM_BITS,
            bloom_hashes: WAL_BLOOM_HASHES,
            bloom_set_bits: self.bloom.set_bits(),
            bloom_fpr_x10000: self.bloom.estimated_fpr_x10000(),
            last_write_us: self.last_write_us.min(MAX_SAFE_JS_INT),
            last_fsync_us: self.last_fsync_us.min(MAX_SAFE_JS_INT),
            recent_frames,
        }
    }

    /// Appends a checksummed frame sequentially to disk with real `sync_data()` durability.
    ///
    /// Failure-atomic: disk write and `sync_data()` complete *before* oldest-segment eviction
    /// or live in-memory index/Bloom updates so an I/O error never corrupts live state.
    pub fn append(
        &mut self,
        req: &ValidatedWalAppend,
        now_unix_ms: u64,
    ) -> Result<WalAppendOutcome, StorageError> {
        let ts = now_unix_ms.min(MAX_SAFE_JS_INT);
        let (encoded, crc) = encode_frame(ts, req.key(), req.value())?;
        let frame_len_u32 = u32::try_from(encoded.len()).unwrap_or(u32::MAX);
        let frame_len_u16 = u16::try_from(encoded.len()).unwrap_or(u16::MAX);

        let active_bytes = self
            .segments
            .get(&self.active_segment_id)
            .map_or(0, |s| s.bytes);
        let max_keys = usize::try_from(self.config.max_index_keys).unwrap_or(0);
        let exceeds_segment =
            active_bytes.saturating_add(frame_len_u32) > self.config.segment_max_bytes;
        let exceeds_key_cap = !self.index.contains_key(req.key()) && self.index.len() >= max_keys;
        let need_rotate = (exceeds_segment || exceeds_key_cap) && active_bytes > 0;

        let (target_seg_id, offset, write_us, fsync_us, pending_new_seg) = if need_rotate {
            if self.active_segment_id >= MAX_SEGMENT_ID {
                return Err(StorageError::InvalidConfig {
                    reason: "segment_id ceiling (99999999) reached",
                });
            }
            let new_seg_id = self.active_segment_id.saturating_add(1);
            let new_path = segment_path(&self.config.data_dir, new_seg_id);
            let mut new_file = open_segment_rw(&new_path)?;
            let (w_us, f_us) = match write_and_sync_at(&mut new_file, 0, &encoded) {
                Ok(timings) => timings,
                Err(err) => {
                    drop(new_file);
                    let _ = fs::remove_file(&new_path);
                    return Err(err);
                }
            };
            (new_seg_id, 0u32, w_us, f_us, Some((new_path, new_file)))
        } else {
            let (w_us, f_us) =
                match write_and_sync_at(&mut self.active_file, active_bytes, &encoded) {
                    Ok(timings) => timings,
                    Err(err) => {
                        let _ = self.active_file.set_len(u64::from(active_bytes));
                        return Err(err);
                    }
                };
            (self.active_segment_id, active_bytes, w_us, f_us, None)
        };

        // Disk write & sync succeeded: commit segment transition & memory updates.
        let mut rotated = false;
        if let Some((new_path, new_file)) = pending_new_seg {
            self.active_segment_id = target_seg_id;
            self.active_file = new_file;
            self.segments.insert(
                target_seg_id,
                SegmentMeta {
                    path: new_path,
                    bytes: frame_len_u32,
                    frame_count: 1,
                },
            );
            self.rotation_count = self.rotation_count.saturating_add(1);
            rotated = true;
        } else if let Some(meta) = self.segments.get_mut(&target_seg_id) {
            meta.bytes = offset.saturating_add(frame_len_u32);
            meta.frame_count = meta.frame_count.saturating_add(1);
        }

        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.total_frames = self.total_frames.saturating_add(1);
        self.last_write_us = write_us;
        self.last_fsync_us = fsync_us;

        let loc = RecordLocation {
            seq,
            segment_id: target_seg_id,
            offset,
            frame_len: frame_len_u16,
        };
        self.bloom.insert(req.key().as_bytes());
        self.index.insert(req.key().to_owned(), loc);
        self.seq_locations.insert(seq, loc);

        let decoded = DecodedFrame {
            offset,
            frame_len: frame_len_u16,
            crc32: crc,
            timestamp_ms: ts,
            key: req.key().to_owned(),
            value: req.value().to_owned(),
        };
        push_recent_frame(&mut self.recent_frames, target_seg_id, seq, &decoded);

        // Enforce both max_segments and max_index_keys hard ceilings strictly.
        let evicted_segments = self.evict_excess_segments()?;

        let detail = build_frame_detail(seq, target_seg_id, &decoded, &encoded);
        Ok(WalAppendOutcome {
            frame: detail,
            write_us,
            fsync_us,
            rotated,
            evicted_segments,
        })
    }

    /// Probes the Bloom filter first (`0` disk reads on negative), then verifies against the
    /// in-memory index and reads + CRC32-verifies the exact frame bytes from disk on hit.
    pub fn lookup(&self, req: &ValidatedWalLookup) -> Result<WalLookupOutcome, StorageError> {
        let total_start = Instant::now();
        let (might_exist, probes) = self.bloom.might_contain(req.key().as_bytes());
        let bloom_probe_indices = probes.to_vec();

        if !might_exist {
            return Ok(WalLookupOutcome {
                key: req.key().to_owned(),
                status: WalLookupStatus::BloomRejected,
                disk_reads: 0,
                elapsed_us: elapsed_us_clamped(total_start),
                disk_read_us: 0,
                bloom_probe_indices,
                crc_verified: false,
                frame: None,
            });
        }

        let Some(&loc) = self.index.get(req.key()) else {
            return Ok(WalLookupOutcome {
                key: req.key().to_owned(),
                status: WalLookupStatus::BloomFalsePositive,
                disk_reads: 0,
                elapsed_us: elapsed_us_clamped(total_start),
                disk_read_us: 0,
                bloom_probe_indices,
                crc_verified: false,
                frame: None,
            });
        };

        let disk_start = Instant::now();
        let raw = self.read_frame_bytes(loc)?;
        let decoded = decode_single_frame(loc.segment_id, loc.offset, &raw)?;
        if decoded.key != req.key() {
            return Err(StorageError::SegmentCorrupt {
                segment_id: loc.segment_id,
                offset: loc.offset,
                reason: "indexed frame key mismatch on disk read",
            });
        }
        let disk_read_us = elapsed_us_clamped(disk_start);

        let detail = build_frame_detail(loc.seq, loc.segment_id, &decoded, &raw);
        Ok(WalLookupOutcome {
            key: req.key().to_owned(),
            status: WalLookupStatus::DiskHit,
            disk_reads: 1,
            elapsed_us: elapsed_us_clamped(total_start),
            disk_read_us,
            bloom_probe_indices,
            crc_verified: true,
            frame: Some(detail),
        })
    }

    /// Reads exact on-disk bytes for frame `seq` and returns parsed byte-offset hex details.
    pub fn inspect_frame(&self, seq: u64) -> Result<WalFrameDetail, StorageError> {
        let &loc = self
            .seq_locations
            .get(&seq)
            .ok_or(StorageError::NotFound { seq })?;
        let raw = self.read_frame_bytes(loc)?;
        let decoded = decode_single_frame(loc.segment_id, loc.offset, &raw)?;
        Ok(build_frame_detail(loc.seq, loc.segment_id, &decoded, &raw))
    }

    /// Runs a non-destructive Bit-Flip or Torn-Write simulation against an isolated in-memory copy
    /// of the active segment using the exact real [`replay_segment_bytes`] verifier.
    pub fn simulate_fault(
        &self,
        req: &ValidatedWalFaultSim,
    ) -> Result<WalFaultSimulation, StorageError> {
        let latest_active_loc = || -> Result<RecordLocation, StorageError> {
            self.seq_locations
                .values()
                .filter(|loc| loc.segment_id == self.active_segment_id)
                .max_by_key(|loc| loc.offset)
                .copied()
                .ok_or(StorageError::NotFound { seq: 0 })
        };

        let target_loc = match req.fault() {
            // Spec 21 §4.1: TornWriteTail always targets the active segment's tail frame.
            WalFaultKind::TornWriteTail => latest_active_loc()?,
            WalFaultKind::BitFlipPayload | WalFaultKind::BitFlipHeader => match req.target_seq() {
                Some(seq) => {
                    let loc = *self
                        .seq_locations
                        .get(&seq)
                        .ok_or(StorageError::NotFound { seq })?;
                    if loc.segment_id != self.active_segment_id {
                        return Err(StorageError::NotFound { seq });
                    }
                    loc
                }
                None => latest_active_loc()?,
            },
        };

        let seg_meta =
            self.segments
                .get(&self.active_segment_id)
                .ok_or(StorageError::NotFound {
                    seq: target_loc.seq,
                })?;
        let cap = usize::try_from(self.config.segment_max_bytes).unwrap_or(0);
        let (mut isolated_bytes, _) = read_segment_capped(&seg_meta.path, cap)?;

        let baseline = replay_segment_bytes(&isolated_bytes);
        let total_frames_before = u32::try_from(baseline.frames.len()).unwrap_or(u32::MAX);

        let frame_start = usize::try_from(target_loc.offset).unwrap_or(0);
        let frame_len = usize::from(target_loc.frame_len);
        let frame_end = frame_start.saturating_add(frame_len);
        if frame_end > isolated_bytes.len() || frame_len < WAL_FRAME_HEADER_BYTES {
            return Err(StorageError::NotFound {
                seq: target_loc.seq,
            });
        }

        let key_len = isolated_bytes
            .get(frame_start.saturating_add(12)..frame_start.saturating_add(14))
            .and_then(|s| <[u8; 2]>::try_from(s).ok())
            .map_or(0usize, |b| usize::from(u16::from_le_bytes(b)));

        let (mutated_offset, byte_before, byte_after, bit_index, damaged_rel_offset, damaged_slice) =
            match req.fault() {
                WalFaultKind::BitFlipPayload => {
                    let rel = WAL_FRAME_HEADER_BYTES
                        .saturating_add(key_len)
                        .min(frame_len.saturating_sub(1));
                    let abs = frame_start.saturating_add(rel);
                    let before = isolated_bytes.get(abs).copied().unwrap_or(0);
                    let after = before ^ 0x01;
                    if let Some(slot) = isolated_bytes.get_mut(abs) {
                        *slot = after;
                    }
                    let damaged = isolated_bytes
                        .get(frame_start..frame_end)
                        .unwrap_or_default()
                        .to_vec();
                    (
                        u32::try_from(abs).unwrap_or(u32::MAX),
                        before,
                        after,
                        0u8,
                        Some(u16::try_from(rel).unwrap_or(0)),
                        damaged,
                    )
                }
                WalFaultKind::BitFlipHeader => {
                    let rel = 4usize;
                    let abs = frame_start.saturating_add(rel);
                    let before = isolated_bytes.get(abs).copied().unwrap_or(0);
                    let after = before ^ 0x01;
                    if let Some(slot) = isolated_bytes.get_mut(abs) {
                        *slot = after;
                    }
                    let damaged = isolated_bytes
                        .get(frame_start..frame_end)
                        .unwrap_or_default()
                        .to_vec();
                    (
                        u32::try_from(abs).unwrap_or(u32::MAX),
                        before,
                        after,
                        0u8,
                        Some(u16::try_from(rel).unwrap_or(0)),
                        damaged,
                    )
                }
                WalFaultKind::TornWriteTail => {
                    let keep_rel = (frame_len / 2).max(1);
                    let cut_abs = frame_start.saturating_add(keep_rel);
                    let before = isolated_bytes.get(cut_abs).copied().unwrap_or(0);
                    isolated_bytes.truncate(cut_abs);
                    let damaged = isolated_bytes
                        .get(frame_start..cut_abs)
                        .unwrap_or_default()
                        .to_vec();
                    (
                        u32::try_from(cut_abs).unwrap_or(u32::MAX),
                        before,
                        0u8,
                        0u8,
                        Some(u16::try_from(keep_rel.saturating_sub(1)).unwrap_or(0)),
                        damaged,
                    )
                }
            };

        let replay_start = Instant::now();
        let report = replay_segment_bytes(&isolated_bytes);
        let replay_us = elapsed_us_clamped(replay_start);

        let valid_frames_recovered = u32::try_from(report.frames.len()).unwrap_or(u32::MAX);
        let (corrupt_offset, truncated_bytes, expected_crc32, observed_crc32) = match report.corrupt
        {
            Some(c) => (
                c.offset,
                c.truncated_bytes,
                c.stored_crc32,
                c.computed_crc32,
            ),
            None => (
                u32::try_from(report.valid_end_offset).unwrap_or(u32::MAX),
                0,
                None,
                None,
            ),
        };

        Ok(WalFaultSimulation {
            fault: req.fault(),
            segment_id: self.active_segment_id,
            target_seq: target_loc.seq,
            mutated_offset,
            byte_before,
            byte_after,
            bit_index,
            total_frames_before,
            valid_frames_recovered,
            corrupt_offset,
            truncated_bytes,
            expected_crc32,
            observed_crc32,
            replay_us,
            steps: report.steps,
            damaged_frame_hex: encode_hex_lower(&damaged_slice),
            damaged_rel_offset,
        })
    }

    fn read_frame_bytes(&self, loc: RecordLocation) -> Result<Vec<u8>, StorageError> {
        let len = usize::from(loc.frame_len);
        if !(WAL_FRAME_HEADER_BYTES..=WAL_MAX_FRAME_BYTES).contains(&len) {
            return Err(StorageError::SegmentCorrupt {
                segment_id: loc.segment_id,
                offset: loc.offset,
                reason: "indexed frame length outside bounds",
            });
        }
        let meta = self
            .segments
            .get(&loc.segment_id)
            .ok_or(StorageError::NotFound { seq: loc.seq })?;
        let mut file = File::open(&meta.path).map_err(|source| StorageError::Io {
            op: "open_segment_read",
            source,
        })?;
        file.seek(SeekFrom::Start(u64::from(loc.offset)))
            .map_err(|source| StorageError::Io {
                op: "seek_read",
                source,
            })?;
        let mut buf = vec![0u8; len];
        file.read_exact(&mut buf)
            .map_err(|source| StorageError::Io {
                op: "read_frame_exact",
                source,
            })?;
        Ok(buf)
    }

    /// Evicts oldest non-active segments until BOTH `segments.len() <= max_segments` AND
    /// `index.len() <= max_index_keys`, rebuilding index/Bloom cleanly whenever any segment is evicted.
    fn evict_excess_segments(&mut self) -> Result<u16, StorageError> {
        let max_segs = usize::from(self.config.max_segments);
        let max_keys = usize::try_from(self.config.max_index_keys).unwrap_or(0);
        let mut evicted: u16 = 0;

        while self.segments.len() > max_segs {
            let Some((&oldest_id, _)) = self.segments.iter().next() else {
                break;
            };
            if oldest_id == self.active_segment_id {
                break;
            }
            if let Some((_, meta)) = self.segments.pop_first() {
                remove_segment_file(&meta.path)?;
                evicted = evicted.saturating_add(1);
            }
        }
        if evicted > 0 {
            self.rebuild_memory_structures_from_surviving_segments()?;
        }

        while self.index.len() > max_keys {
            let Some((&oldest_id, _)) = self.segments.iter().next() else {
                break;
            };
            if oldest_id == self.active_segment_id {
                break;
            }
            if let Some((_, meta)) = self.segments.pop_first() {
                remove_segment_file(&meta.path)?;
                evicted = evicted.saturating_add(1);
                self.rebuild_memory_structures_from_surviving_segments()?;
            }
        }

        Ok(evicted)
    }

    fn rebuild_memory_structures_from_surviving_segments(&mut self) -> Result<(), StorageError> {
        let cap = usize::try_from(self.config.segment_max_bytes).unwrap_or(0);
        let existing_seqs: HashMap<(u32, u32), u64> = self
            .seq_locations
            .iter()
            .map(|(&seq, loc)| ((loc.segment_id, loc.offset), seq))
            .collect();

        let mut new_index = HashMap::new();
        let mut new_seq_locations = HashMap::new();
        let mut new_recent = VecDeque::with_capacity(WAL_RECENT_FRAMES_CAP);
        let mut new_bloom = BloomFilter::new();

        for (&seg_id, meta) in &self.segments {
            if meta.bytes == 0 {
                continue;
            }
            let (raw, _) = read_segment_capped(&meta.path, cap)?;
            let report = replay_segment_bytes(&raw);
            for decoded in report.frames {
                let seq = existing_seqs
                    .get(&(seg_id, decoded.offset))
                    .copied()
                    .unwrap_or_else(|| {
                        let s = self.next_seq;
                        self.next_seq = self.next_seq.saturating_add(1);
                        s
                    });
                let loc = RecordLocation {
                    seq,
                    segment_id: seg_id,
                    offset: decoded.offset,
                    frame_len: decoded.frame_len,
                };
                new_bloom.insert(decoded.key.as_bytes());
                new_index.insert(decoded.key.clone(), loc);
                new_seq_locations.insert(seq, loc);
                push_recent_frame(&mut new_recent, seg_id, seq, &decoded);
            }
        }

        self.index = new_index;
        self.seq_locations = new_seq_locations;
        self.recent_frames = new_recent;
        self.bloom = new_bloom;
        Ok(())
    }
}

fn write_and_sync_at(
    file: &mut File,
    offset: u32,
    encoded: &[u8],
) -> Result<(u64, u64), StorageError> {
    let write_start = Instant::now();
    file.seek(SeekFrom::Start(u64::from(offset)))
        .map_err(|source| StorageError::Io {
            op: "seek_append",
            source,
        })?;
    file.write_all(encoded).map_err(|source| StorageError::Io {
        op: "write_frame",
        source,
    })?;
    let write_us = elapsed_us_clamped(write_start);

    let sync_start = Instant::now();
    file.sync_data().map_err(|source| StorageError::Io {
        op: "sync_data",
        source,
    })?;
    let fsync_us = elapsed_us_clamped(sync_start);
    Ok((write_us, fsync_us))
}

fn remove_segment_file(path: &Path) -> Result<(), StorageError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(StorageError::Io {
            op: "remove_old_segment",
            source,
        }),
    }
}

fn push_recent_frame(
    recent: &mut VecDeque<WalFrameSummary>,
    segment_id: u32,
    seq: u64,
    decoded: &DecodedFrame,
) {
    if recent.len() >= WAL_RECENT_FRAMES_CAP {
        let _ = recent.pop_front();
    }
    recent.push_back(WalFrameSummary {
        seq,
        segment_id,
        offset: decoded.offset,
        frame_len: decoded.frame_len,
        crc32: decoded.crc32,
        timestamp_ms: decoded.timestamp_ms,
        key: decoded.key.clone(),
        value: decoded.value.clone(),
    });
}

fn segment_path(dir: &Path, segment_id: u32) -> PathBuf {
    dir.join(format!("wal-{segment_id:08}.log"))
}

fn parse_segment_filename(name: &str) -> Option<u32> {
    let body = name.strip_prefix("wal-")?.strip_suffix(".log")?;
    if body.len() != 8 || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = body.parse::<u32>().ok()?;
    if id == 0 { None } else { Some(id) }
}

fn discover_segments(dir: &Path) -> Result<BTreeMap<u32, PathBuf>, StorageError> {
    let mut found = BTreeMap::new();
    let entries = fs::read_dir(dir).map_err(|source| StorageError::Io {
        op: "read_dir",
        source,
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|source| StorageError::Io {
            op: "read_dir_entry",
            source,
        })?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(seg_id) = entry.file_name().to_str().and_then(parse_segment_filename) {
            found.insert(seg_id, path);
        }
    }
    Ok(found)
}

fn open_segment_rw(path: &Path) -> Result<File, StorageError> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|source| StorageError::Io {
            op: "open_segment_rw",
            source,
        })
}

fn read_segment_capped(path: &Path, cap: usize) -> Result<(Vec<u8>, usize), StorageError> {
    let mut file = File::open(path).map_err(|source| StorageError::Io {
        op: "open_segment",
        source,
    })?;
    let meta = file.metadata().map_err(|source| StorageError::Io {
        op: "metadata_segment",
        source,
    })?;
    let file_len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
    let read_len = file_len.min(cap);
    let oversized_tail = file_len.saturating_sub(read_len);
    let mut buf = vec![0u8; read_len];
    file.read_exact(&mut buf)
        .map_err(|source| StorageError::Io {
            op: "read_segment",
            source,
        })?;
    Ok((buf, oversized_tail))
}

fn elapsed_us_clamped(start: Instant) -> u64 {
    start.elapsed().as_micros().min(u128::from(MAX_SAFE_JS_INT)) as u64
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(u128::from(MAX_SAFE_JS_INT)) as u64)
}
