//! Fixed-size (`8,192`-bit / `1 KiB`), zero-allocation, `5`-hash Bloom filter.

use protocol_schema::{WAL_BLOOM_BITS, WAL_BLOOM_HASHES};

const BLOOM_WORDS: usize = (WAL_BLOOM_BITS as usize) / 64;
const BLOOM_MASK: u64 = (WAL_BLOOM_BITS as u64) - 1;
const SEED_PRIMARY: u64 = 0xCBF2_9CE4_8422_2325;
const SEED_SECONDARY: u64 = 0x9E37_79B9_7F4A_7C15;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Fixed-memory Bloom filter enabling `O(1)` negative key rejection with `0` disk reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloomFilter {
    words: [u64; BLOOM_WORDS],
    set_bits: u32,
}

impl Default for BloomFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl BloomFilter {
    /// Creates an empty `8,192`-bit Bloom filter (`1 KiB` fixed footprint).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            words: [0u64; BLOOM_WORDS],
            set_bits: 0,
        }
    }

    /// Resets all bits to zero without heap allocation.
    pub fn clear(&mut self) {
        self.words.fill(0);
        self.set_bits = 0;
    }

    /// Computes the `5` deterministic bit indices (`0..8_192`) for `key` via Kirsch-Mitzenmacher
    /// double hashing (`h1 + i * h2 mod 8192`, with odd `h2` for full-ring coverage).
    #[must_use]
    pub fn probe_indices(key: &[u8]) -> [u16; WAL_BLOOM_HASHES as usize] {
        let h1 = splitmix64(fnv1a_64_seeded(key, SEED_PRIMARY));
        let h2 = splitmix64(fnv1a_64_seeded(key, SEED_SECONDARY)) | 1;

        let mut indices = [0u16; WAL_BLOOM_HASHES as usize];
        for (i, slot) in indices.iter_mut().enumerate() {
            let offset = (i as u64).wrapping_mul(h2);
            *slot = (h1.wrapping_add(offset) & BLOOM_MASK) as u16;
        }
        indices
    }

    /// Inserts `key` into the Bloom filter and returns the `5` bit indices set.
    pub fn insert(&mut self, key: &[u8]) -> [u16; WAL_BLOOM_HASHES as usize] {
        let indices = Self::probe_indices(key);
        for bit in indices {
            let word_idx = usize::from(bit) / 64;
            let bit_mask = 1u64 << (u32::from(bit) % 64);
            if let Some(word) = self.words.get_mut(word_idx)
                && (*word & bit_mask) == 0
            {
                *word |= bit_mask;
                self.set_bits = self.set_bits.saturating_add(1);
            }
        }
        indices
    }

    /// Tests whether `key` might exist (`false` guarantees non-membership with `0` disk reads).
    #[must_use]
    pub fn might_contain(&self, key: &[u8]) -> (bool, [u16; WAL_BLOOM_HASHES as usize]) {
        let indices = Self::probe_indices(key);
        for bit in indices {
            let word_idx = usize::from(bit) / 64;
            let bit_mask = 1u64 << (u32::from(bit) % 64);
            let is_set = self
                .words
                .get(word_idx)
                .is_some_and(|word| (*word & bit_mask) != 0);
            if !is_set {
                return (false, indices);
            }
        }
        (true, indices)
    }

    /// Number of bits currently set (`0..=8_192`).
    #[must_use]
    pub const fn set_bits(&self) -> u32 {
        self.set_bits
    }

    /// Analytical estimated false-positive rate `(set_bits / m)^k` scaled by `10_000`
    /// (`0..=10_000`, where `125` == `1.25%`).
    #[must_use]
    pub fn estimated_fpr_x10000(&self) -> u32 {
        let fill = f64::from(self.set_bits) / f64::from(WAL_BLOOM_BITS);
        let fpr = fill.powi(i32::from(WAL_BLOOM_HASHES));
        let scaled = (fpr * 10_000.0).round();
        if !scaled.is_finite() || scaled <= 0.0 {
            0
        } else if scaled >= 10_000.0 {
            10_000
        } else {
            scaled as u32
        }
    }
}

fn fnv1a_64_seeded(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = seed ^ (bytes.len() as u64);
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
