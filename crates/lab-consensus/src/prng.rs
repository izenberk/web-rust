//! Deterministic zero-dependency SplitMix64 PRNG and FNV-1a 64-bit state digest hasher.

const HEX_DIGITS: [u8; 16] = *b"0123456789abcdef";

/// Pure deterministic 64-bit SplitMix64 pseudo-random number generator.
///
/// Guarantees bit-exact identical sequences across CPU architectures and operating systems
/// for any 64-bit seed without external dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Initializes a deterministic stream from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the generator and returns the next uniformly distributed `u64`.
    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic integer in the inclusive range `min..=max`.
    #[must_use]
    pub fn range_inclusive_u32(&mut self, min: u32, max: u32) -> u32 {
        if min >= max {
            return min;
        }
        let span = u64::from(max.saturating_sub(min)).saturating_add(1);
        let offset = (self.next_u64() % span) as u32;
        min.saturating_add(offset)
    }
}

/// Deterministic 64-bit FNV-1a digest builder for bit-exact Raft state verification.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1a64 {
    hash: u64,
}

impl Fnv1a64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    /// Creates a new FNV-1a 64-bit hasher.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            hash: Self::OFFSET_BASIS,
        }
    }

    /// Feeds a single byte into the digest.
    pub fn write_u8(&mut self, byte: u8) {
        self.hash ^= u64::from(byte);
        self.hash = self.hash.wrapping_mul(Self::PRIME);
    }

    /// Feeds a byte slice into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u8(b);
        }
    }

    /// Feeds a little-endian `u32` into the digest.
    pub fn write_u32(&mut self, val: u32) {
        self.write_bytes(&val.to_le_bytes());
    }

    /// Feeds a little-endian `u64` into the digest.
    pub fn write_u64(&mut self, val: u64) {
        self.write_bytes(&val.to_le_bytes());
    }

    /// Returns the raw 64-bit digest.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.hash
    }

    /// Formats the 64-bit digest as a 16-character lowercase hexadecimal string.
    #[must_use]
    pub fn finish_hex(self) -> String {
        let mut out = String::with_capacity(16);
        for byte in self.hash.to_be_bytes() {
            let hi = usize::from(byte >> 4);
            let lo = usize::from(byte & 0x0F);
            if let Some(&ch) = HEX_DIGITS.get(hi) {
                out.push(char::from(ch));
            }
            if let Some(&ch) = HEX_DIGITS.get(lo) {
                out.push(char::from(ch));
            }
        }
        out
    }
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}
