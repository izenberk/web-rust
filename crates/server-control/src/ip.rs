//! Zero-allocation CIDR matcher and fail-closed reverse-proxy client IP extraction.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::error::ServerControlError;
use crate::{MAX_HEADER_VALUE_BYTES, MAX_XFF_HOPS};

/// Normalized IPv4 or IPv6 CIDR range with host bits pre-masked to zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpCidr {
    network: IpAddr,
    prefix_len: u8,
}

impl IpCidr {
    /// Parses an IP or `IP/prefix` string into a normalized [`IpCidr`].
    ///
    /// Canonicalizes IPv4-mapped IPv6 addresses (`::ffff:a.b.c.d`) to IPv4 so proxy
    /// matching and per-IP caps behave identically on dual-stack sockets.
    pub fn parse(input: &str) -> Result<Self, ServerControlError> {
        Self::parse_at(input, 0)
    }

    pub(crate) fn parse_at(input: &str, index: usize) -> Result<Self, ServerControlError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(ServerControlError::InvalidCidr { index });
        }

        let mut parts = trimmed.split('/');
        let Some(ip_part) = parts.next() else {
            return Err(ServerControlError::InvalidCidr { index });
        };
        let prefix_part = parts.next();
        if parts.next().is_some() {
            return Err(ServerControlError::InvalidCidr { index });
        }

        let parsed_ip: IpAddr = ip_part
            .trim()
            .parse()
            .map_err(|_| ServerControlError::InvalidCidr { index })?;

        let (canonical_ip, max_bits, default_prefix, mapped_v4_adjusted) = match parsed_ip {
            IpAddr::V4(v4) => (IpAddr::V4(v4), 32u8, 32u8, false),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => (IpAddr::V4(v4), 32u8, 32u8, true),
                None => (IpAddr::V6(v6), 128u8, 128u8, false),
            },
        };

        let prefix_len = match prefix_part {
            None => default_prefix,
            Some(raw_prefix) => {
                let raw: u8 = raw_prefix
                    .trim()
                    .parse()
                    .map_err(|_| ServerControlError::InvalidCidr { index })?;
                if mapped_v4_adjusted {
                    if !(96..=128).contains(&raw) {
                        return Err(ServerControlError::InvalidCidr { index });
                    }
                    raw - 96
                } else {
                    if raw > max_bits {
                        return Err(ServerControlError::InvalidCidr { index });
                    }
                    raw
                }
            }
        };

        let network = mask_ip(canonical_ip, prefix_len);
        Ok(Self {
            network,
            prefix_len,
        })
    }

    /// Returns `true` if `ip` falls inside this CIDR range.
    #[must_use]
    pub fn contains(&self, ip: IpAddr) -> bool {
        let canonical = ip.to_canonical();
        match (self.network, canonical) {
            (IpAddr::V4(net), IpAddr::V4(candidate)) => {
                let mask = v4_mask(self.prefix_len);
                (u32::from(candidate) & mask) == u32::from(net)
            }
            (IpAddr::V6(net), IpAddr::V6(candidate)) => {
                let mask = v6_mask(self.prefix_len);
                (u128::from(candidate) & mask) == u128::from(net)
            }
            _ => false,
        }
    }

    /// Returns the masked network address.
    #[must_use]
    pub const fn network(&self) -> IpAddr {
        self.network
    }

    /// Returns the prefix length (`0..=32` for IPv4, `0..=128` for IPv6).
    #[must_use]
    pub const fn prefix_len(&self) -> u8 {
        self.prefix_len
    }
}

/// Reverse-proxy forwarding headers inspected when the TCP peer is in `trusted_proxies`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForwardingHeaders<'a> {
    /// Cloudflare authoritative client IP header (`CF-Connecting-IP`), highest precedence.
    pub cf_connecting_ip: Option<&'a str>,
    /// Standard comma-separated proxy hop chain (`X-Forwarded-For`).
    pub x_forwarded_for: Option<&'a str>,
    /// Single-hop proxy header (`X-Real-IP`), lowest precedence.
    pub x_real_ip: Option<&'a str>,
}

/// Resolves the canonical client IP for rate limiting and connection caps.
///
/// 1. If `peer` is not in `trusted`, immediately ignores forwarding headers and returns `peer`.
/// 2. If `peer` is trusted and `CF-Connecting-IP` is present:
///    - Validates length (`<= MAX_HEADER_VALUE_BYTES`), parses `IpAddr`, canonicalizes, and
///      requires the resolved IP not to be a trusted proxy.
///    - On any failure, fails closed directly to `peer` (never falling through to `XFF`/`X-Real-IP`).
/// 3. Else if `X-Forwarded-For` is present:
///    - If `len > MAX_HEADER_VALUE_BYTES`, fails closed directly to `peer`.
///    - Walks up to [`MAX_XFF_HOPS`] comma-separated entries right-to-left and returns the
///      rightmost valid IP not in `trusted` (failing closed to `peer` on malformed hops).
/// 4. Else (when both `CF-Connecting-IP` and `X-Forwarded-For` are absent), falls back to
///    `X-Real-IP` if valid, within cap, and not itself a trusted proxy; otherwise returns `peer`.
#[must_use]
pub fn extract_client_ip_from_headers(
    peer: IpAddr,
    headers: ForwardingHeaders<'_>,
    trusted: &[IpCidr],
) -> IpAddr {
    let canonical_peer = peer.to_canonical();
    if !is_trusted(canonical_peer, trusted) {
        return canonical_peer;
    }

    if let Some(raw_cf) = headers.cf_connecting_ip {
        if raw_cf.len() > MAX_HEADER_VALUE_BYTES {
            return canonical_peer;
        }
        let Ok(parsed) = raw_cf.trim().parse::<IpAddr>() else {
            return canonical_peer;
        };
        let canonical_cf = parsed.to_canonical();
        if is_trusted(canonical_cf, trusted) {
            return canonical_peer;
        }
        return canonical_cf;
    }

    if let Some(raw_xff) = headers.x_forwarded_for {
        if raw_xff.len() > MAX_HEADER_VALUE_BYTES {
            return canonical_peer;
        }
        for hop in raw_xff.rsplit(',').take(MAX_XFF_HOPS) {
            let trimmed = hop.trim();
            let Ok(parsed) = trimmed.parse::<IpAddr>() else {
                // Fail closed on malformed forwarding chain hop: do not walk past corrupt entries
                // or fall through to `X-Real-IP`.
                return canonical_peer;
            };
            let canonical_hop = parsed.to_canonical();
            if !is_trusted(canonical_hop, trusted) {
                return canonical_hop;
            }
        }
        return canonical_peer;
    }

    if let Some(raw_real) = headers.x_real_ip
        && raw_real.len() <= MAX_HEADER_VALUE_BYTES
        && let Ok(parsed) = raw_real.trim().parse::<IpAddr>()
    {
        let canonical_real = parsed.to_canonical();
        if !is_trusted(canonical_real, trusted) {
            return canonical_real;
        }
    }

    canonical_peer
}

/// Backward-compatible wrapper inspecting `X-Forwarded-For` and `X-Real-IP` without `CF-Connecting-IP`.
#[must_use]
pub fn extract_client_ip(
    peer: IpAddr,
    xff: Option<&str>,
    x_real_ip: Option<&str>,
    trusted: &[IpCidr],
) -> IpAddr {
    extract_client_ip_from_headers(
        peer,
        ForwardingHeaders {
            cf_connecting_ip: None,
            x_forwarded_for: xff,
            x_real_ip,
        },
        trusted,
    )
}

fn is_trusted(ip: IpAddr, trusted: &[IpCidr]) -> bool {
    trusted.iter().any(|cidr| cidr.contains(ip))
}

fn mask_ip(ip: IpAddr, prefix_len: u8) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(Ipv4Addr::from(u32::from(v4) & v4_mask(prefix_len))),
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & v6_mask(prefix_len))),
    }
}

const fn v4_mask(prefix_len: u8) -> u32 {
    if prefix_len == 0 {
        0
    } else if prefix_len >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix_len)
    }
}

const fn v6_mask(prefix_len: u8) -> u128 {
    if prefix_len == 0 {
        0
    } else if prefix_len >= 128 {
        u128::MAX
    } else {
        u128::MAX << (128 - prefix_len)
    }
}
