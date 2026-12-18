//! Pre-allocated `32 MiB` Mechanical Sympathy Lab arena (`64 B` aligned AoS, SoA, and counter banks).

use std::mem::{align_of, size_of};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use protocol_schema::SYMPATHY_MAX_ENTITIES;

use crate::error::SympathyError;
use crate::{CACHE_LINE_BYTES, SYMPATHY_MAX_ARENA_BYTES, SYMPATHY_MAX_WORKER_THREADS};

/// Single `64 B` cache-line-aligned entity for Array-of-Structs (AoS) benchmarking.
///
/// Hot scan fields occupy bytes `0..16` (`25%` of each cache line); cold metadata occupies
/// bytes `16..64` (`75%` cache-line waste during hot-field scans).
#[derive(Debug, Clone, Copy)]
#[repr(C, align(64))]
pub struct Entity {
    pub pos_x: f32,
    pub vel_x: f32,
    pub weight: f32,
    pub flags: u32,
    pub cold: [u64; 6],
}

/// Struct-of-Arrays (SoA) mirror holding the exact same `262,144` entities (`16 MiB` total).
///
/// Hot scan columns occupy `4 MiB` contiguously (`100%` cache-line utilization), while the
/// `12 MiB` cold payload remains completely untouched during hot-field scans.
#[derive(Debug)]
pub struct EntityColumns {
    pub pos_x: Box<[f32]>,
    pub vel_x: Box<[f32]>,
    pub weight: Box<[f32]>,
    pub flags: Box<[u32]>,
    pub cold: Box<[[u64; 6]]>,
}

/// False Sharing baseline: all `8` atomic counters packed into a single `64 B` cache line.
#[derive(Debug)]
#[repr(C, align(64))]
pub struct PackedCounters {
    pub slots: [AtomicU64; SYMPATHY_MAX_WORKER_THREADS],
}

impl PackedCounters {
    /// Creates a zeroed packed counter bank.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
            ],
        }
    }

    /// Resets all counter slots to `0`.
    pub fn reset(&self) {
        for slot in &self.slots {
            slot.store(0, Ordering::Relaxed);
        }
    }
}

impl Default for PackedCounters {
    fn default() -> Self {
        Self::new()
    }
}

/// Single `64 B` cache-line-isolated atomic counter preventing MESI false sharing.
#[derive(Debug)]
#[repr(C, align(64))]
pub struct PaddedCounter {
    pub value: AtomicU64,
}

impl PaddedCounter {
    /// Creates a zeroed cache-line-padded atomic counter.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            value: AtomicU64::new(0),
        }
    }
}

impl Default for PaddedCounter {
    fn default() -> Self {
        Self::new()
    }
}

/// False Sharing optimized bank: `8` counters each isolated on its own `64 B` cache line (`512 B`).
#[derive(Debug)]
#[repr(C, align(64))]
pub struct PaddedCounters {
    pub slots: [PaddedCounter; SYMPATHY_MAX_WORKER_THREADS],
}

impl PaddedCounters {
    /// Creates a zeroed padded counter bank.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
                PaddedCounter::new(),
            ],
        }
    }

    /// Resets all padded counter slots to `0`.
    pub fn reset(&self) {
        for slot in &self.slots {
            slot.value.store(0, Ordering::Relaxed);
        }
    }
}

impl Default for PaddedCounters {
    fn default() -> Self {
        Self::new()
    }
}

// Compile-time hardware layout assertions guaranteeing exact 64 B cache-line geometry.
const _: () = assert!(size_of::<Entity>() == CACHE_LINE_BYTES);
const _: () = assert!(align_of::<Entity>() == CACHE_LINE_BYTES);
const _: () = assert!(size_of::<PackedCounters>() == CACHE_LINE_BYTES);
const _: () = assert!(align_of::<PackedCounters>() == CACHE_LINE_BYTES);
const _: () = assert!(size_of::<PaddedCounter>() == CACHE_LINE_BYTES);
const _: () = assert!(align_of::<PaddedCounter>() == CACHE_LINE_BYTES);
const _: () =
    assert!(size_of::<PaddedCounters>() == CACHE_LINE_BYTES * SYMPATHY_MAX_WORKER_THREADS);

/// Fixed `32 MiB` pre-allocated startup arena backing all Mechanical Sympathy Lab runs.
#[derive(Debug)]
pub struct SympathyArena {
    pub(crate) aos: Box<[Entity]>,
    pub(crate) soa: EntityColumns,
    pub(crate) packed: PackedCounters,
    pub(crate) padded: PaddedCounters,
    pub(crate) in_use: AtomicBool,
    allocated_bytes: usize,
}

impl SympathyArena {
    /// Allocates and deterministically initializes the fixed `32 MiB` AoS + SoA arena.
    pub fn new() -> Result<Self, SympathyError> {
        let capacity = SYMPATHY_MAX_ENTITIES as usize;
        let aos_bytes = capacity.saturating_mul(size_of::<Entity>());
        let soa_hot_bytes = capacity.saturating_mul(size_of::<f32>() * 3 + size_of::<u32>());
        let soa_cold_bytes = capacity.saturating_mul(size_of::<[u64; 6]>());
        let total_bytes = aos_bytes
            .saturating_add(soa_hot_bytes)
            .saturating_add(soa_cold_bytes);

        if total_bytes > SYMPATHY_MAX_ARENA_BYTES {
            return Err(SympathyError::ArenaBudgetExceeded {
                actual: total_bytes,
                max: SYMPATHY_MAX_ARENA_BYTES,
            });
        }

        let mut aos = Vec::with_capacity(capacity);
        let mut pos_x = Vec::with_capacity(capacity);
        let mut vel_x = Vec::with_capacity(capacity);
        let mut weight = Vec::with_capacity(capacity);
        let mut flags = Vec::with_capacity(capacity);
        let mut cold = Vec::with_capacity(capacity);

        // Deterministic xorshift64 LCG so AoS and SoA carry identical non-zero data and
        // physical memory pages are pre-faulted cleanly at startup.
        let mut rng: u64 = 0x517C_C1B7_2722_0A95;
        let mut next_u64 = || -> u64 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        for idx in 0..capacity {
            let r0 = next_u64();
            let r1 = next_u64();
            let px = ((r0 & 0x3FF) as f32) * 0.0625 + 0.5;
            let vx = (((r0 >> 16) & 0xFF) as f32) * 0.015_625 + 0.125;
            let w = (((r0 >> 32) & 0x7F) as f32) * 0.031_25 + 0.25;
            let fl = ((r1 as u32) & 0xFFFE) | u32::from((idx & 3) != 0);
            let cold_payload = [
                r1,
                r1.wrapping_add(1),
                r1.wrapping_add(2),
                r1.wrapping_add(3),
                r1.wrapping_add(4),
                r1.wrapping_add(5),
            ];

            aos.push(Entity {
                pos_x: px,
                vel_x: vx,
                weight: w,
                flags: fl,
                cold: cold_payload,
            });
            pos_x.push(px);
            vel_x.push(vx);
            weight.push(w);
            flags.push(fl);
            cold.push(cold_payload);
        }

        Ok(Self {
            aos: aos.into_boxed_slice(),
            soa: EntityColumns {
                pos_x: pos_x.into_boxed_slice(),
                vel_x: vel_x.into_boxed_slice(),
                weight: weight.into_boxed_slice(),
                flags: flags.into_boxed_slice(),
                cold: cold.into_boxed_slice(),
            },
            packed: PackedCounters::new(),
            padded: PaddedCounters::new(),
            in_use: AtomicBool::new(false),
            allocated_bytes: total_bytes,
        })
    }

    /// Maximum entity count supported by the pre-allocated AoS and SoA datasets (`262,144`).
    #[must_use]
    pub const fn entity_capacity(&self) -> usize {
        SYMPATHY_MAX_ENTITIES as usize
    }

    /// Exact heap byte footprint of the pre-allocated AoS + SoA datasets (`33,554,432 B` / `32 MiB`).
    #[must_use]
    pub const fn allocated_bytes(&self) -> usize {
        self.allocated_bytes
    }
}
