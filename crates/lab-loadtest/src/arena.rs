//! Pre-allocated, immutable benchmark payload tiers and fixed-slot contention targets.

use std::mem::size_of;
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, RwLock};

use protocol_schema::{
    BenchPayload, MAX_LOAD_PAYLOAD_BYTES, MIN_LOAD_PAYLOAD_BYTES, access_bench_payload,
    archive_bench_payload,
};
use rkyv::util::AlignedVec;

use crate::error::LoadTestError;
use crate::{CONTENTION_SLOTS, MAX_ARENA_BYTES, PAYLOAD_TIER_COUNT, PAYLOADS_PER_TIER};

const TIER_SIZES: [u16; PAYLOAD_TIER_COUNT] = [64, 128, 256, 512, 1_024, 2_048, 4_096];

const _: () = assert!(CONTENTION_SLOTS.is_power_of_two());
const _: () = assert!(PAYLOADS_PER_TIER.is_power_of_two());

/// Cache-line-isolated atomic slot preventing false sharing across worker threads.
#[repr(align(64))]
pub(crate) struct AlignedAtomicU64(pub(crate) AtomicU64);

/// Pre-allocated fixed 64-slot shared state for Contention benchmark modes.
pub(crate) struct ContentionTargets {
    pub(crate) mutex: Mutex<[u64; CONTENTION_SLOTS]>,
    pub(crate) rwlock: RwLock<[u64; CONTENTION_SLOTS]>,
    pub(crate) lock_free: Box<[AlignedAtomicU64; CONTENTION_SLOTS]>,
}

/// Pre-serialized JSON and `rkyv` payload buffers for a single power-of-two size tier.
pub(crate) struct PayloadTier {
    pub(crate) json: Box<[Box<[u8]>]>,
    pub(crate) rkyv: Box<[AlignedVec]>,
}

/// Immutable startup-allocated workload arena (`<= MAX_ARENA_BYTES`).
///
/// Pre-builds all serialization payloads and contention tables once at initialization so
/// user parameters never trigger unbounded heap allocation during benchmark execution.
pub struct LoadArena {
    pub(crate) tiers: Box<[PayloadTier]>,
    pub(crate) contention: ContentionTargets,
    allocated_bytes: usize,
}

impl LoadArena {
    /// Pre-allocates and validates all payload tiers and contention targets within [`MAX_ARENA_BYTES`].
    pub fn new() -> Result<Self, LoadTestError> {
        let mut tiers = Vec::with_capacity(PAYLOAD_TIER_COUNT);
        let mut allocated_bytes: usize = 0;

        for (tier_idx, &tier_size) in TIER_SIZES.iter().enumerate() {
            let mut json_slots = Vec::with_capacity(PAYLOADS_PER_TIER);
            let mut rkyv_slots = Vec::with_capacity(PAYLOADS_PER_TIER);

            for slot_idx in 0..PAYLOADS_PER_TIER {
                let payload = build_deterministic_payload(tier_idx, tier_size, slot_idx);

                let json_bytes = serde_json::to_vec(&payload)
                    .map_err(|_| LoadTestError::ArenaInitFailed)?
                    .into_boxed_slice();
                let mut rkyv_bytes =
                    archive_bench_payload(&payload).map_err(|_| LoadTestError::ArenaInitFailed)?;
                rkyv_bytes.shrink_to_fit();

                // Verify round-trip integrity at startup so runtime failures are unrepresentable
                // under normal operation.
                let _ = access_bench_payload(rkyv_bytes.as_slice())
                    .map_err(|_| LoadTestError::ArenaInitFailed)?;

                allocated_bytes = allocated_bytes
                    .saturating_add(json_bytes.len())
                    .saturating_add(rkyv_bytes.capacity());

                if allocated_bytes > MAX_ARENA_BYTES {
                    return Err(LoadTestError::ArenaBudgetExceeded {
                        actual: allocated_bytes,
                        max: MAX_ARENA_BYTES,
                    });
                }

                json_slots.push(json_bytes);
                rkyv_slots.push(rkyv_bytes);
            }

            allocated_bytes = allocated_bytes
                .saturating_add(size_of::<Box<[u8]>>() * PAYLOADS_PER_TIER)
                .saturating_add(size_of::<AlignedVec>() * PAYLOADS_PER_TIER);

            tiers.push(PayloadTier {
                json: json_slots.into_boxed_slice(),
                rkyv: rkyv_slots.into_boxed_slice(),
            });
        }

        allocated_bytes =
            allocated_bytes.saturating_add(size_of::<PayloadTier>() * PAYLOAD_TIER_COUNT);

        let lock_free_slots = std::array::from_fn(|i| AlignedAtomicU64(AtomicU64::new(i as u64)));
        let contention = ContentionTargets {
            mutex: Mutex::new(std::array::from_fn(|i| i as u64)),
            rwlock: RwLock::new(std::array::from_fn(|i| i as u64)),
            lock_free: Box::new(lock_free_slots),
        };

        allocated_bytes = allocated_bytes
            .saturating_add(size_of::<[u64; CONTENTION_SLOTS]>() * 2)
            .saturating_add(size_of::<[AlignedAtomicU64; CONTENTION_SLOTS]>());

        if allocated_bytes > MAX_ARENA_BYTES {
            return Err(LoadTestError::ArenaBudgetExceeded {
                actual: allocated_bytes,
                max: MAX_ARENA_BYTES,
            });
        }

        Ok(Self {
            tiers: tiers.into_boxed_slice(),
            contention,
            allocated_bytes,
        })
    }

    /// Exact pre-allocated payload and contention table footprint in bytes (`<= MAX_ARENA_BYTES`).
    #[must_use]
    pub const fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }

    /// Maps any requested `payload_bytes` to its pre-allocated ceiling power-of-two tier size
    /// (`64, 128, 256, 512, 1024, 2048, or 4096` bytes).
    #[must_use]
    pub const fn tier_size_for(payload_bytes: u16) -> u16 {
        if payload_bytes <= MIN_LOAD_PAYLOAD_BYTES {
            MIN_LOAD_PAYLOAD_BYTES
        } else if payload_bytes >= MAX_LOAD_PAYLOAD_BYTES {
            MAX_LOAD_PAYLOAD_BYTES
        } else {
            let pow2 = payload_bytes.next_power_of_two();
            if pow2 > MAX_LOAD_PAYLOAD_BYTES {
                MAX_LOAD_PAYLOAD_BYTES
            } else {
                pow2
            }
        }
    }

    pub(crate) fn tier_for(&self, payload_bytes: u16) -> Option<&PayloadTier> {
        let tier_size = Self::tier_size_for(payload_bytes);
        let idx = (tier_size.trailing_zeros() as usize)
            .saturating_sub(6)
            .min(PAYLOAD_TIER_COUNT - 1);
        self.tiers.get(idx)
    }
}

fn build_deterministic_payload(tier_idx: usize, tier_size: u16, slot_idx: usize) -> BenchPayload {
    let id = ((tier_idx as u64) << 16) | (slot_idx as u64) | 1;
    let ts_ns = 1_700_000_000_000_000_000u64.wrapping_add(id.wrapping_mul(1_000));
    let flags = ((tier_size as u32) << 8) | (slot_idx as u32);
    let tags = vec![
        String::from("lab"),
        String::from("loadtest"),
        format!("tier-{tier_size}"),
        format!("slot-{slot_idx:02}"),
    ];
    let mut data = Vec::with_capacity(usize::from(tier_size));
    for i in 0..usize::from(tier_size) {
        let byte = (((i.wrapping_mul(31)) ^ slot_idx.wrapping_mul(17) ^ tier_idx) & 0xFF) as u8;
        data.push(byte.max(1));
    }

    BenchPayload {
        id,
        ts_ns,
        flags,
        tags,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::align_of;

    #[test]
    fn aligned_atomic_occupies_full_cache_line() {
        assert!(align_of::<AlignedAtomicU64>() >= 64);
        assert!(size_of::<AlignedAtomicU64>() >= 64);
    }
}
