//! Acceptance and property tests matching Spec 21 (`docs/specs/21-binary-wal.md`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use lab_storage::{
    BloomFilter, StorageError, WalConfig, WalEngine, crc32_ieee, decode_single_frame, encode_frame,
    replay_segment_bytes,
};
use protocol_schema::{
    ValidatedWalAppend, ValidatedWalFaultSim, ValidatedWalLookup, WAL_BLOOM_BITS,
    WAL_FRAME_HEADER_BYTES, WalAppendRequest, WalFaultKind, WalFaultSimRequest, WalLookupRequest,
    WalLookupStatus, WalReplayStepStatus,
};

static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(1);

fn temp_wal_dir(label: &str) -> PathBuf {
    let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web-rust-wal-test-{}-{}-{}",
        label,
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn make_append(key: &str, value: &str) -> ValidatedWalAppend {
    ValidatedWalAppend::try_from(WalAppendRequest {
        key: key.to_owned(),
        value: value.to_owned(),
    })
    .expect("valid append request")
}

fn make_lookup(key: &str) -> ValidatedWalLookup {
    ValidatedWalLookup::try_from(WalLookupRequest {
        key: key.to_owned(),
    })
    .expect("valid lookup request")
}

#[test]
fn oracle_1_crc32_ieee_standard_vectors() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32_ieee(b""), 0x0000_0000);
    assert_eq!(crc32_ieee(b"a"), 0xE8B7_BE43);
}

#[test]
fn oracle_2_bloom_filter_zero_false_negatives_and_low_fpr() {
    let mut bloom = BloomFilter::new();
    for i in 0..500u32 {
        let key = format!("present:key:{i:04}");
        let indices = bloom.insert(key.as_bytes());
        for idx in indices {
            assert!(u32::from(idx) < WAL_BLOOM_BITS);
        }
    }

    // Zero false negatives across all inserted keys.
    for i in 0..500u32 {
        let key = format!("present:key:{i:04}");
        let (might, indices) = bloom.might_contain(key.as_bytes());
        assert!(might, "Bloom filter must never produce a false negative");
        assert_eq!(indices.len(), 5);
    }

    // Observed false-positive rate over 1,000 disjoint keys must stay well under 5%.
    let mut fps = 0u32;
    for i in 0..1_000u32 {
        let key = format!("absent:probe:{i:04}");
        if bloom.might_contain(key.as_bytes()).0 {
            fps += 1;
        }
    }
    assert!(
        fps < 50,
        "Bloom filter FPR too high for 500 keys in 8192 bits: {fps}/1000"
    );
    assert!(bloom.set_bits() > 0 && bloom.set_bits() <= WAL_BLOOM_BITS);
    assert!(bloom.estimated_fpr_x10000() < 500);
}

#[test]
fn oracle_3_frame_roundtrip_exact_offsets_and_single_bit_sensitivity() {
    let ts = 1_700_000_000_123u64;
    let (raw, crc) = encode_frame(ts, "k", "val").expect("encode frame");
    assert_eq!(raw.len(), WAL_FRAME_HEADER_BYTES + 1 + 3);
    assert_eq!(&raw[0..4], &crc.to_le_bytes());
    assert_eq!(&raw[4..12], &ts.to_le_bytes());
    assert_eq!(&raw[12..14], &1u16.to_le_bytes());
    assert_eq!(&raw[14..18], &3u32.to_le_bytes());
    assert_eq!(&raw[18..19], b"k");
    assert_eq!(&raw[19..22], b"val");

    let decoded = decode_single_frame(1, 0, &raw).expect("decode valid frame");
    assert_eq!(decoded.crc32, crc);
    assert_eq!(decoded.timestamp_ms, ts);
    assert_eq!(decoded.key, "k");
    assert_eq!(decoded.value, "val");

    // Flipping ANY bit anywhere in the frame must fail verification cleanly.
    for byte_idx in 0..raw.len() {
        for bit in 0..8u8 {
            let mut mutated = raw.clone();
            mutated[byte_idx] ^= 1u8 << bit;
            assert!(
                decode_single_frame(1, 0, &mutated).is_err(),
                "flip at byte {byte_idx} bit {bit} must fail"
            );
        }
    }
}

#[test]
fn oracle_4_empty_seed_and_restart_persistence_replay() {
    let dir = temp_wal_dir("seed-restart");
    {
        let mut engine = WalEngine::open(WalConfig::new(dir.clone())).expect("open fresh WAL");
        let snap = engine.snapshot();
        assert_eq!(snap.total_frames, 4);
        assert_eq!(snap.live_keys, 4);
        assert_eq!(snap.recent_frames.len(), 4);

        for i in 1..=3u32 {
            let out = engine
                .append(
                    &make_append(&format!("user:k{i}"), &format!("payload-{i}")),
                    1_700_000_001_000 + u64::from(i),
                )
                .expect("append user frame");
            assert_eq!(out.frame.summary.seq, 4 + u64::from(i));
            assert!(!out.rotated);
        }
    }

    // Reopen from disk and confirm all 7 frames recover identically.
    let reopened = WalEngine::open(WalConfig::new(dir.clone())).expect("reopen WAL");
    let snap = reopened.snapshot();
    assert_eq!(snap.total_frames, 7);
    assert_eq!(snap.live_keys, 7);
    assert_eq!(reopened.boot_truncated_bytes(), 0);

    let hit = reopened
        .lookup(&make_lookup("user:k3"))
        .expect("lookup persisted key");
    assert_eq!(hit.status, WalLookupStatus::DiskHit);
    assert_eq!(hit.disk_reads, 1);
    assert!(hit.crc_verified);
    assert_eq!(hit.frame.expect("frame detail").summary.value, "payload-3");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_5_boot_corrupt_tail_and_bitflip_truncation() {
    let dir = temp_wal_dir("boot-truncate");
    let seg_path = dir.join("wal-00000001.log");
    let valid_bytes_before: u64;

    {
        let mut engine = WalEngine::open(WalConfig::new(dir.clone())).expect("open WAL");
        valid_bytes_before = u64::from(engine.snapshot().active_segment_bytes);
        // Append a 5th frame that we will corrupt on disk.
        let _ = engine
            .append(
                &make_append("tail:victim", "will-be-damaged"),
                1_700_000_002_000,
            )
            .expect("append victim frame");
    }

    // Corrupt the last byte of frame 5 directly on disk + append 7 torn garbage bytes.
    {
        let mut raw = fs::read(&seg_path).expect("read segment");
        let last_idx = raw.len() - 1;
        raw[last_idx] ^= 0x01;
        raw.extend_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22, 0x33]);
        let mut f = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&seg_path)
            .expect("open segment for tamper");
        f.write_all(&raw).expect("write tampered bytes");
        f.sync_all().expect("sync tampered file");
    }

    let recovered = WalEngine::open(WalConfig::new(dir.clone())).expect("recover WAL");
    assert_eq!(recovered.snapshot().total_frames, 4);
    assert_eq!(recovered.snapshot().live_keys, 4);
    assert!(recovered.boot_truncated_bytes() > 0);
    assert_eq!(
        fs::metadata(&seg_path).expect("meta").len(),
        valid_bytes_before
    );
    assert_eq!(
        recovered
            .lookup(&make_lookup("tail:victim"))
            .expect("lookup truncated key")
            .status,
        WalLookupStatus::BloomRejected
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_6_segment_rotation_eviction_and_bloom_rebuild() {
    let dir = temp_wal_dir("rotation");
    let cfg = WalConfig {
        data_dir: dir.clone(),
        segment_max_bytes: 1_024,
        max_segments: 2,
        max_index_keys: 256,
    };
    let mut engine = WalEngine::open(cfg).expect("open small-segment WAL");

    let mut saw_rotation = false;
    let mut saw_eviction = false;
    for i in 0..40u32 {
        let key = format!("rot:key:{i:02}");
        let val = format!("payload-value-for-rotation-test-index-{i:02}-padding-aaaa");
        let out = engine
            .append(&make_append(&key, &val), 1_700_000_010_000 + u64::from(i))
            .expect("append during rotation");
        if out.rotated {
            saw_rotation = true;
        }
        if out.evicted_segments > 0 {
            saw_eviction = true;
        }
    }

    assert!(saw_rotation, "must rotate when segment hits 1024 B");
    assert!(
        saw_eviction,
        "must evict oldest segment past max_segments=2"
    );

    let snap = engine.snapshot();
    assert!(snap.segment_count <= 2);
    assert!(snap.rotation_count >= 2);
    assert!(snap.total_disk_bytes <= 2_048);

    // Oldest seed key ("arch:runtime") was evicted and Bloom filter rebuilt -> BloomRejected (0 disk reads).
    let evicted = engine
        .lookup(&make_lookup("arch:runtime"))
        .expect("lookup evicted key");
    assert_eq!(evicted.status, WalLookupStatus::BloomRejected);
    assert_eq!(evicted.disk_reads, 0);

    // Latest key still hits cleanly on disk.
    let latest = engine
        .lookup(&make_lookup("rot:key:39"))
        .expect("lookup latest key");
    assert_eq!(latest.status, WalLookupStatus::DiskHit);
    assert_eq!(latest.disk_reads, 1);
    assert!(latest.crc_verified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_7_and_8_lookup_inspect_and_non_destructive_fault_simulation() {
    let dir = temp_wal_dir("fault-sim");
    let engine = WalEngine::open(WalConfig::new(dir.clone())).expect("open seeded WAL");

    // 7a. Negative Bloom reject (0 disk reads).
    let miss = engine
        .lookup(&make_lookup("definitely:missing:key"))
        .expect("lookup absent key");
    assert_eq!(miss.status, WalLookupStatus::BloomRejected);
    assert_eq!(miss.disk_reads, 0);
    assert_eq!(miss.bloom_probe_indices.len(), 5);
    assert!(miss.frame.is_none());

    // 7b. Positive disk hit + frame hex inspection.
    let hit = engine
        .lookup(&make_lookup("wal:framing"))
        .expect("lookup seed key");
    assert_eq!(hit.status, WalLookupStatus::DiskHit);
    assert_eq!(hit.disk_reads, 1);
    assert!(hit.crc_verified);
    let detail = hit.frame.expect("frame detail");
    let inspected = engine
        .inspect_frame(detail.summary.seq)
        .expect("inspect frame");
    assert_eq!(inspected, detail);
    assert_eq!(
        inspected.frame_hex.len(),
        usize::from(inspected.summary.frame_len) * 2
    );

    // Unknown frame seq returns NotFound cleanly.
    assert!(matches!(
        engine.inspect_frame(999_999),
        Err(StorageError::NotFound { seq: 999_999 })
    ));

    // 8. Isolated fault simulations never mutate live WAL state.
    let snap_before = engine.snapshot();

    for fault in [
        WalFaultKind::BitFlipPayload,
        WalFaultKind::BitFlipHeader,
        WalFaultKind::TornWriteTail,
    ] {
        let req = ValidatedWalFaultSim::try_from(WalFaultSimRequest {
            fault,
            target_seq: Some(4),
        })
        .expect("valid fault req");
        let sim = engine.simulate_fault(&req).expect("simulate fault");
        assert_eq!(sim.fault, fault);
        assert_eq!(sim.total_frames_before, 4);
        assert_eq!(sim.valid_frames_recovered, 3);
        assert!(sim.truncated_bytes > 0);
        assert!(!sim.damaged_frame_hex.is_empty());

        let last_step = sim.steps.last().expect("replay has terminal step");
        match fault {
            WalFaultKind::BitFlipPayload | WalFaultKind::BitFlipHeader => {
                assert_eq!(last_step.status, WalReplayStepStatus::CorruptCrc);
                assert_ne!(sim.expected_crc32, sim.observed_crc32);
                assert_eq!(sim.byte_before ^ 0x01, sim.byte_after);
            }
            WalFaultKind::TornWriteTail => {
                assert_eq!(last_step.status, WalReplayStepStatus::TornTail);
            }
        }
    }

    // Live WAL snapshot and frame 4 lookup remain 100% intact after all fault simulations.
    assert_eq!(engine.snapshot(), snap_before);
    let still_ok = engine
        .lookup(&make_lookup("fault:recovery"))
        .expect("lookup frame 4 post-sim");
    assert_eq!(still_ok.status, WalLookupStatus::DiskHit);
    assert!(still_ok.crc_verified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn property_replay_never_panics_on_arbitrary_bytes() {
    let mut state = 0x5EED_CAFE_1234_5678u64;
    let mut next_byte = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state & 0xFF) as u8
    };

    for len in [0usize, 1, 4, 17, 18, 19, 20, 64, 338, 1_024] {
        for _ in 0..24 {
            let buf: Vec<u8> = (0..len).map(|_| next_byte()).collect();
            let report = replay_segment_bytes(&buf);
            assert!(report.valid_end_offset <= buf.len());
            assert!(report.steps.len() <= protocol_schema::WAL_MAX_REPLAY_STEPS);
        }
    }
}

#[test]
fn redteam_max_index_keys_hard_cap_no_thrashing_and_boot_cap() {
    let dir = temp_wal_dir("key-cap");
    let cfg = WalConfig {
        data_dir: dir.clone(),
        segment_max_bytes: 262_144,
        max_segments: 8,
        max_index_keys: 16,
    };
    let mut engine = WalEngine::open(cfg.clone()).expect("open WAL");
    for i in 0..40u32 {
        let out = engine
            .append(
                &make_append(&format!("k:{i:03}"), "v"),
                1_700_000_050_000 + u64::from(i),
            )
            .expect("append under key cap");
        let snap = engine.snapshot();
        assert!(
            snap.live_keys <= 16,
            "live_keys {} exceeded max_index_keys 16 after append {i}",
            snap.live_keys
        );
        assert!(snap.segment_count <= 8);
        let _ = out;
    }

    // Reopen must also preserve live_keys <= 16.
    let reopened = WalEngine::open(cfg).expect("reopen key-capped WAL");
    assert!(reopened.snapshot().live_keys <= 16);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn redteam_boundaries_canonical_trim_active_segment_fault_and_max_seg_id() {
    // 1. Exact 20 B (1+1) and 338 B (64+256) frame bounds; untrimmed leading/trailing spaces rejected.
    let (min_raw, _) = encode_frame(1_700_000_000_000, "a", "b").expect("min frame");
    assert_eq!(min_raw.len(), 20);
    let max_k = "k".repeat(64);
    let max_v = "v".repeat(256);
    let (max_raw, _) = encode_frame(1_700_000_000_000, &max_k, &max_v).expect("max frame");
    assert_eq!(max_raw.len(), 338);
    assert!(encode_frame(1_700_000_000_000, " leading", "ok").is_err());
    assert!(encode_frame(1_700_000_000_000, "ok", "trailing ").is_err());

    // 2. TornWriteTail always targets active segment's tail frame; rotated segment returns NotFound.
    let dir = temp_wal_dir("fault-bounds");
    let cfg = WalConfig {
        data_dir: dir.clone(),
        segment_max_bytes: 1_024,
        max_segments: 4,
        max_index_keys: 128,
    };
    let mut engine = WalEngine::open(cfg).expect("open WAL");
    let torn_req = ValidatedWalFaultSim::try_from(WalFaultSimRequest {
        fault: WalFaultKind::TornWriteTail,
        target_seq: Some(1),
    })
    .expect("valid torn req");
    let sim = engine.simulate_fault(&torn_req).expect("torn sim");
    assert_eq!(
        sim.target_seq, 4,
        "TornWriteTail must always target the active segment's tail frame"
    );
    assert_eq!(sim.valid_frames_recovered, 3);

    // Force rotation to segment 2; bit-flipping seq 1 (now in rotated segment 1) must fail NotFound.
    for i in 0..16u32 {
        let _ = engine
            .append(
                &make_append(&format!("pad:{i:02}"), &"x".repeat(80)),
                1_700_000_100_000 + u64::from(i),
            )
            .expect("append to trigger rotation");
    }
    assert!(engine.snapshot().active_segment_id >= 2);
    let old_seg_req = ValidatedWalFaultSim::try_from(WalFaultSimRequest {
        fault: WalFaultKind::BitFlipPayload,
        target_seq: Some(1),
    })
    .expect("valid old seq req");
    assert!(matches!(
        engine.simulate_fault(&old_seg_req),
        Err(StorageError::NotFound { seq: 1 })
    ));
    let _ = fs::remove_dir_all(&dir);

    // 3. 8-digit segment ID ceiling (wal-99999999.log) fails closed instead of writing 9-digit files.
    let max_dir = temp_wal_dir("max-seg-id");
    fs::create_dir_all(&max_dir).expect("create dir");
    let seg_path = max_dir.join(format!("wal-{:08}.log", lab_storage::MAX_SEGMENT_ID));
    let (seed_bytes, _) =
        encode_frame(1_700_000_000_000, "last:seg", &"z".repeat(250)).expect("encode");
    // Fill near 1024 B so next append must rotate.
    let mut initial = Vec::new();
    for _ in 0..3 {
        initial.extend_from_slice(&seed_bytes);
    }
    fs::write(&seg_path, &initial).expect("write max segment");

    let mut max_engine = WalEngine::open(WalConfig {
        data_dir: max_dir.clone(),
        segment_max_bytes: 1_024,
        max_segments: 2,
        max_index_keys: 64,
    })
    .expect("open max segment");
    let err = max_engine.append(
        &make_append("overflow:seg", &"q".repeat(250)),
        1_700_000_000_500,
    );
    assert!(
        matches!(err, Err(StorageError::InvalidConfig { .. })),
        "must fail closed at segment_id 99999999 instead of creating 9-digit filename"
    );
    let _ = fs::remove_dir_all(&max_dir);
}
