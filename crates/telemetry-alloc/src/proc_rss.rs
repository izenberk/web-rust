//! Allocation-free Linux `/proc/self/status` `VmRSS` reader and pure parser.

#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(any(target_os = "linux", test))]
use std::io::{self, Read};

use crate::BYTES_PER_KIB;
#[cfg(any(target_os = "linux", test))]
use crate::{MAX_PROC_READ_ITERS, PROC_STATUS_BUF_BYTES};

/// Reads the current process resident set size (RSS) in bytes from `/proc/self/status`.
///
/// Uses a fixed stack buffer (`PROC_STATUS_BUF_BYTES`) so calling this on the 100 ms HUD
/// path performs zero heap allocations. Returns `None` on non-Linux hosts or on any I/O
/// or parse error.
#[must_use]
pub fn read_process_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let mut file = File::open("/proc/self/status").ok()?;
        read_rss_from_reader(&mut file)
    }

    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn read_rss_from_reader<R: Read>(reader: &mut R) -> Option<u64> {
    let mut buf = [0u8; PROC_STATUS_BUF_BYTES];
    let mut filled = 0usize;

    for _ in 0..MAX_PROC_READ_ITERS {
        let Some(dst) = buf.get_mut(filled..) else {
            break;
        };
        if dst.is_empty() {
            break;
        }
        match reader.read(dst) {
            Ok(0) => break,
            Ok(n) => filled = filled.saturating_add(n),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }

    parse_proc_status_vm_rss_bytes(buf.get(..filled)?)
}

/// Parses `VmRSS:` (in KiB) from raw `/proc/self/status` bytes and returns bytes (`KiB * 1024`).
///
/// Operates directly on `&[u8]` without requiring whole-file UTF-8 validity or heap allocation.
#[must_use]
pub fn parse_proc_status_vm_rss_bytes(raw: &[u8]) -> Option<u64> {
    for line in raw.split(|&b| b == b'\n') {
        let Some(rest) = line.strip_prefix(b"VmRSS:") else {
            continue;
        };

        let trimmed = trim_ascii_horizontal(rest);
        let mut kib: u64 = 0;
        let mut digit_count = 0usize;

        for &b in trimmed {
            if b.is_ascii_digit() {
                kib = kib.checked_mul(10)?.checked_add(u64::from(b - b'0'))?;
                digit_count += 1;
            } else {
                break;
            }
        }

        if digit_count == 0 {
            return None;
        }

        let after_digits = trimmed.get(digit_count..)?;
        let (&first_sep, _) = after_digits.split_first()?;
        if !is_horizontal_ws(first_sep) {
            return None;
        }

        let unit = trim_ascii_horizontal(after_digits);
        if unit != b"kB" {
            return None;
        }

        return kib.checked_mul(BYTES_PER_KIB);
    }

    None
}

fn is_horizontal_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t')
}

fn trim_ascii_horizontal(mut slice: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = slice.split_first() {
        if is_horizontal_ws(first) {
            slice = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = slice.split_last() {
        if is_horizontal_ws(last) || last == b'\r' {
            slice = rest;
        } else {
            break;
        }
    }
    slice
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FlakyReader<'a> {
        data: &'a [u8],
        pos: usize,
        chunk_size: usize,
        eintr_remaining: usize,
        fail_with_error: bool,
    }

    impl Read for FlakyReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.eintr_remaining > 0 {
                self.eintr_remaining -= 1;
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "simulated EINTR",
                ));
            }
            if self.fail_with_error {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"));
            }
            if self.pos >= self.data.len() {
                return Ok(0);
            }
            let n = (self.data.len() - self.pos)
                .min(self.chunk_size)
                .min(buf.len());
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[test]
    fn eintr_retry_and_chunked_reads_succeed() {
        let sample = b"Name:\ttest\nVmRSS:\t 2048 kB\nThreads:\t4\n";
        let mut reader = FlakyReader {
            data: sample,
            pos: 0,
            chunk_size: 7,
            eintr_remaining: 3,
            fail_with_error: false,
        };
        assert_eq!(
            read_rss_from_reader(&mut reader),
            Some(2048 * BYTES_PER_KIB)
        );
    }

    #[test]
    fn io_error_returns_none() {
        let mut reader = FlakyReader {
            data: b"VmRSS: 100 kB\n",
            pos: 0,
            chunk_size: 64,
            eintr_remaining: 0,
            fail_with_error: true,
        };
        assert_eq!(read_rss_from_reader(&mut reader), None);
    }

    #[test]
    fn oversized_stream_stops_at_stack_buffer_cap() {
        // VmRSS before 8,192 B cap succeeds even when total stream exceeds 8,192 B.
        let mut before_cap = b"VmRSS: 321 kB\n".to_vec();
        before_cap.resize(PROC_STATUS_BUF_BYTES + 2_048, b'x');
        let mut r1 = FlakyReader {
            data: &before_cap,
            pos: 0,
            chunk_size: 2_048,
            eintr_remaining: 0,
            fail_with_error: false,
        };
        assert_eq!(read_rss_from_reader(&mut r1), Some(321 * BYTES_PER_KIB));

        // VmRSS placed after 8,192 B cap is safely ignored (bounded read).
        let mut after_cap = vec![b'\n'; PROC_STATUS_BUF_BYTES];
        after_cap.extend_from_slice(b"VmRSS: 321 kB\n");
        let mut r2 = FlakyReader {
            data: &after_cap,
            pos: 0,
            chunk_size: 2_048,
            eintr_remaining: 0,
            fail_with_error: false,
        };
        assert_eq!(read_rss_from_reader(&mut r2), None);
    }
}
