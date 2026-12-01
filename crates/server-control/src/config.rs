//! Validated runtime configuration and environment parsing for `server-control`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use lab_loadtest::RunnerConfig;

use crate::error::ServerControlError;
use crate::ip::IpCidr;
use crate::{
    CONTROL_RT_MAX_THREADS, JOB_RATE_LIMIT_MS, MAX_CONCURRENT_VIEWERS, MAX_CONNECTIONS_PER_IP,
    MAX_QUEUE_DEPTH, MAX_TRUSTED_PROXIES, SLOW_VIEWER_TIMEOUT_MS, TELEMETRY_INTERVAL_MS,
};

const MIN_RATE_LIMIT_MS: u64 = 100;
const MAX_RATE_LIMIT_MS: u64 = 60_000;
const MIN_TELEMETRY_INTERVAL_MS: u64 = 10;
const MAX_TELEMETRY_INTERVAL_MS: u64 = 5_000;
const MIN_SLOW_VIEWER_TIMEOUT_MS: u64 = 100;
const MAX_SLOW_VIEWER_TIMEOUT_MS: u64 = 60_000;

/// Validated configuration for the Mission Control server and dual Tokio runtimes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// TCP bind address for HTTP and WebSocket listeners (default `127.0.0.1:8080`).
    pub bind_addr: SocketAddr,
    /// Allowlist of reverse-proxy CIDRs permitted to supply `X-Forwarded-For` / `X-Real-IP`.
    pub trusted_proxies: Vec<IpCidr>,
    /// Bounds-checked Load Arena execution config.
    pub runner: RunnerConfig,
    /// Global concurrent WebSocket viewer cap (`1..=MAX_CONCURRENT_VIEWERS`).
    pub max_viewers: usize,
    /// Per-IP concurrent WebSocket connection cap (`1..=MAX_CONNECTIONS_PER_IP`).
    pub max_connections_per_ip: usize,
    /// Global waiting queue depth cap (`1..=MAX_QUEUE_DEPTH`).
    pub max_queue_depth: usize,
    /// Per-IP job submission cooldown in milliseconds (`100..=60_000`).
    pub rate_limit_ms: u64,
    /// Always-On HUD telemetry tick interval in milliseconds (`10..=5_000`).
    pub telemetry_interval_ms: u64,
    /// Sustained lag / unresponsiveness cutoff in milliseconds (`100..=60_000`).
    pub slow_viewer_timeout_ms: u64,
    /// Worker threads for `rt-control` (`1..=CONTROL_RT_MAX_THREADS`).
    pub control_worker_threads: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        let mut trusted_proxies = Vec::with_capacity(2);
        if let Ok(v4) = IpCidr::parse("127.0.0.1/32") {
            trusted_proxies.push(v4);
        }
        if let Ok(v6) = IpCidr::parse("::1/128") {
            trusted_proxies.push(v6);
        }

        Self {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080),
            trusted_proxies,
            runner: RunnerConfig::default(),
            max_viewers: MAX_CONCURRENT_VIEWERS,
            max_connections_per_ip: MAX_CONNECTIONS_PER_IP,
            max_queue_depth: MAX_QUEUE_DEPTH,
            rate_limit_ms: JOB_RATE_LIMIT_MS,
            telemetry_interval_ms: TELEMETRY_INTERVAL_MS,
            slow_viewer_timeout_ms: SLOW_VIEWER_TIMEOUT_MS,
            control_worker_threads: default_control_worker_threads(),
        }
    }
}

impl ServerConfig {
    /// Validates every numeric bound, CIDR list cap, and nested [`RunnerConfig`].
    pub fn validate(&self) -> Result<(), ServerControlError> {
        if self.trusted_proxies.len() > MAX_TRUSTED_PROXIES {
            return Err(ServerControlError::TooManyTrustedProxies {
                actual: self.trusted_proxies.len(),
                max: MAX_TRUSTED_PROXIES,
            });
        }

        self.runner.validate()?;

        check_usize("max_viewers", self.max_viewers, 1, MAX_CONCURRENT_VIEWERS)?;
        check_usize(
            "max_connections_per_ip",
            self.max_connections_per_ip,
            1,
            MAX_CONNECTIONS_PER_IP,
        )?;
        check_usize("max_queue_depth", self.max_queue_depth, 1, MAX_QUEUE_DEPTH)?;
        check_u64(
            "rate_limit_ms",
            self.rate_limit_ms,
            MIN_RATE_LIMIT_MS,
            MAX_RATE_LIMIT_MS,
        )?;
        check_u64(
            "telemetry_interval_ms",
            self.telemetry_interval_ms,
            MIN_TELEMETRY_INTERVAL_MS,
            MAX_TELEMETRY_INTERVAL_MS,
        )?;
        check_u64(
            "slow_viewer_timeout_ms",
            self.slow_viewer_timeout_ms,
            MIN_SLOW_VIEWER_TIMEOUT_MS,
            MAX_SLOW_VIEWER_TIMEOUT_MS,
        )?;
        check_usize(
            "control_worker_threads",
            self.control_worker_threads,
            1,
            CONTROL_RT_MAX_THREADS,
        )?;

        Ok(())
    }

    /// Loads optional overrides from environment variables and validates the result.
    ///
    /// Supported variables:
    /// - `BIND_ADDR` (default `127.0.0.1:8080`)
    /// - `TRUSTED_PROXIES` (comma-separated CIDRs; empty disables forwarding headers)
    /// - `CONTROL_WORKER_THREADS` (`1..=2`)
    /// - `WORKLOAD_MAX_THREADS` (`1..=8`)
    pub fn from_env() -> Result<Self, ServerControlError> {
        let mut cfg = Self::default();

        if let Ok(raw_bind) = std::env::var("BIND_ADDR") {
            let trimmed = raw_bind.trim();
            if !trimmed.is_empty() {
                cfg.bind_addr = trimmed.parse::<SocketAddr>().map_err(|_| {
                    ServerControlError::InvalidConfig {
                        field: "bind_addr",
                        actual: 0,
                        min: 1,
                        max: 1,
                    }
                })?;
            }
        }

        if let Ok(raw_proxies) = std::env::var("TRUSTED_PROXIES") {
            cfg.trusted_proxies = parse_trusted_proxies(&raw_proxies)?;
        }

        if let Ok(raw_ctrl) = std::env::var("CONTROL_WORKER_THREADS") {
            cfg.control_worker_threads = parse_env_usize("control_worker_threads", &raw_ctrl)?;
        }

        if let Ok(raw_workers) = std::env::var("WORKLOAD_MAX_THREADS") {
            cfg.runner.max_worker_threads = parse_env_usize("max_worker_threads", &raw_workers)?;
        }

        cfg.validate()?;
        Ok(cfg)
    }
}

/// Parses a comma-separated list of trusted proxy CIDRs (bounded by [`MAX_TRUSTED_PROXIES`]).
pub fn parse_trusted_proxies(raw: &str) -> Result<Vec<IpCidr>, ServerControlError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let mut cidrs = Vec::new();
    for (idx, part) in trimmed.split(',').enumerate() {
        if cidrs.len() >= MAX_TRUSTED_PROXIES {
            return Err(ServerControlError::TooManyTrustedProxies {
                actual: cidrs.len().saturating_add(1),
                max: MAX_TRUSTED_PROXIES,
            });
        }
        cidrs.push(IpCidr::parse_at(part, idx)?);
    }

    Ok(cidrs)
}

fn parse_env_usize(field: &'static str, raw: &str) -> Result<usize, ServerControlError> {
    raw.trim()
        .parse::<usize>()
        .map_err(|_| ServerControlError::InvalidConfig {
            field,
            actual: 0,
            min: 1,
            max: usize::MAX as u64,
        })
}

fn check_usize(
    field: &'static str,
    actual: usize,
    min: usize,
    max: usize,
) -> Result<(), ServerControlError> {
    if !(min..=max).contains(&actual) {
        return Err(ServerControlError::InvalidConfig {
            field,
            actual: actual as u64,
            min: min as u64,
            max: max as u64,
        });
    }
    Ok(())
}

fn check_u64(
    field: &'static str,
    actual: u64,
    min: u64,
    max: u64,
) -> Result<(), ServerControlError> {
    if !(min..=max).contains(&actual) {
        return Err(ServerControlError::InvalidConfig {
            field,
            actual,
            min,
            max,
        });
    }
    Ok(())
}

fn default_control_worker_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .clamp(1, CONTROL_RT_MAX_THREADS)
}
