//! Pure-Rust, zero-unsafe IEEE 802.3 CRC32 checksum implementation (`0xEDB88320`).

/// Computes a single 256-entry IEEE 802.3 CRC32 table value at compile time.
const fn crc32_entry(index: u32) -> u32 {
    let mut c = index;
    let mut bit = 0;
    while bit < 8 {
        if (c & 1) != 0 {
            c = 0xEDB8_8320 ^ (c >> 1);
        } else {
            c >>= 1;
        }
        bit += 1;
    }
    c
}

macro_rules! crc32_row {
    ($base:expr) => {
        [
            crc32_entry($base),
            crc32_entry($base + 1),
            crc32_entry($base + 2),
            crc32_entry($base + 3),
            crc32_entry($base + 4),
            crc32_entry($base + 5),
            crc32_entry($base + 6),
            crc32_entry($base + 7),
            crc32_entry($base + 8),
            crc32_entry($base + 9),
            crc32_entry($base + 10),
            crc32_entry($base + 11),
            crc32_entry($base + 12),
            crc32_entry($base + 13),
            crc32_entry($base + 14),
            crc32_entry($base + 15),
        ]
    };
}

/// 16x16 compile-time IEEE 802.3 CRC32 lookup table (avoids slice indexing in `const fn`).
const CRC32_TABLE: [[u32; 16]; 16] = [
    crc32_row!(0x00),
    crc32_row!(0x10),
    crc32_row!(0x20),
    crc32_row!(0x30),
    crc32_row!(0x40),
    crc32_row!(0x50),
    crc32_row!(0x60),
    crc32_row!(0x70),
    crc32_row!(0x80),
    crc32_row!(0x90),
    crc32_row!(0xA0),
    crc32_row!(0xB0),
    crc32_row!(0xC0),
    crc32_row!(0xD0),
    crc32_row!(0xE0),
    crc32_row!(0xF0),
];

/// Computes the IEEE 802.3 CRC32 checksum of `bytes`.
#[must_use]
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        let idx = ((crc ^ u32::from(b)) & 0xFF) as usize;
        let hi = idx >> 4;
        let lo = idx & 0x0F;
        let entry = CRC32_TABLE
            .get(hi)
            .and_then(|row| row.get(lo))
            .copied()
            .unwrap_or(0);
        crc = (crc >> 8) ^ entry;
    }
    !crc
}
