//! Validated runtime configuration and environment parsing for `server-control`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_WAL_COUNTER: AtomicU64 = AtomicU64::new(1);

use lab_loadtest::RunnerConfig;
use web_ssr::DEFAULT_SITE_ORIGIN;

use crate::admin_auth::AdminAuthConfig;
use crate::error::ServerControlError;
use crate::ip::IpCidr;
use crate::{
    CONTROL_RT_MAX_THREADS, DEFAULT_APP_PORT, JOB_RATE_LIMIT_MS, MAX_CONCURRENT_VIEWERS,
    MAX_CONNECTIONS_PER_IP, MAX_QUEUE_DEPTH, MAX_TRUSTED_PROXIES, SLOW_VIEWER_TIMEOUT_MS,
    TELEMETRY_INTERVAL_MS,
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
    /// Directory persisting owner-authored Markdown articles on disk.
    pub content_data_dir: PathBuf,
    /// Directory persisting Binary WAL segment files (`wal-XXXXXXXX.log`).
    pub wal_data_dir: PathBuf,
    /// Canonical public site origin used for canonical links, sitemap, and RSS.
    pub site_origin: String,
    /// Optional owner admin authentication (`None` disables `/admin/*` fail-closed with `404`).
    pub admin_auth: Option<AdminAuthConfig>,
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
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_APP_PORT),
            trusted_proxies,
            runner: RunnerConfig::default(),
            max_viewers: MAX_CONCURRENT_VIEWERS,
            max_connections_per_ip: MAX_CONNECTIONS_PER_IP,
            max_queue_depth: MAX_QUEUE_DEPTH,
            rate_limit_ms: JOB_RATE_LIMIT_MS,
            telemetry_interval_ms: TELEMETRY_INTERVAL_MS,
            slow_viewer_timeout_ms: SLOW_VIEWER_TIMEOUT_MS,
            control_worker_threads: default_control_worker_threads(),
            content_data_dir: std::env::temp_dir().join("izenberk-test-articles"),
            wal_data_dir: std::env::temp_dir().join(format!(
                "izenberk-test-wal-{}-{}",
                std::process::id(),
                TEST_WAL_COUNTER.fetch_add(1, Ordering::Relaxed)
            )),
            site_origin: DEFAULT_SITE_ORIGIN.to_owned(),
            admin_auth: None,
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
    /// - `BIND_ADDR` (highest precedence `ip:port`; overrides `APP_HOST`/`APP_PORT`)
    /// - `APP_HOST` (default `127.0.0.1`, literal IP address)
    /// - `APP_PORT` (default `8080`, `1..=65535`)
    /// - `TRUSTED_PROXIES` (comma-separated CIDRs; empty disables forwarding headers)
    /// - `CONTROL_WORKER_THREADS` (`1..=2`)
    /// - `WORKLOAD_MAX_THREADS` (`1..=8`)
    pub fn from_env() -> Result<Self, ServerControlError> {
        let mut cfg = Self::default();

        let raw_bind = read_optional_env("BIND_ADDR", "bind_addr")?;
        let raw_host = read_optional_env("APP_HOST", "app_host")?;
        let raw_port = read_optional_env("APP_PORT", "app_port")?;
        cfg.bind_addr = parse_bind_env(
            raw_bind.as_deref(),
            raw_host.as_deref(),
            raw_port.as_deref(),
        )?;

        if let Some(raw_proxies) = read_optional_env("TRUSTED_PROXIES", "trusted_proxies")? {
            cfg.trusted_proxies = parse_trusted_proxies(&raw_proxies)?;
        }

        if let Some(raw_ctrl) =
            read_optional_env("CONTROL_WORKER_THREADS", "control_worker_threads")?
        {
            cfg.control_worker_threads = parse_env_usize("control_worker_threads", &raw_ctrl)?;
        }

        if let Some(raw_workers) = read_optional_env("WORKLOAD_MAX_THREADS", "max_worker_threads")?
        {
            cfg.runner.max_worker_threads = parse_env_usize("max_worker_threads", &raw_workers)?;
        }

        cfg.content_data_dir = match read_optional_env("CONTENT_DATA_DIR", "content_data_dir")? {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir.trim()),
            _ => PathBuf::from("data/articles"),
        };

        cfg.wal_data_dir = match read_optional_env("WAL_DATA_DIR", "wal_data_dir")? {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir.trim()),
            _ => PathBuf::from("data/wal"),
        };

        if let Some(origin) = read_optional_env("SITE_ORIGIN", "site_origin")? {
            let trimmed = origin.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                cfg.site_origin = trimmed.to_owned();
            }
        }

        let raw_admin_token = read_optional_env("ADMIN_AUTH_TOKEN", "admin_auth_token")?;
        let raw_cf_email = read_optional_env("CF_ACCESS_TEAM_EMAIL", "cf_access_team_email")?;
        cfg.admin_auth = AdminAuthConfig::new(raw_admin_token.as_deref(), raw_cf_email.as_deref());

        cfg.validate()?;
        Ok(cfg)
    }
}

fn read_optional_env(
    name: &str,
    field: &'static str,
) -> Result<Option<String>, ServerControlError> {
    match std::env::var(name) {
        Ok(val) => Ok(Some(val)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(ServerControlError::InvalidConfig {
            field,
            actual: 0,
            min: 1,
            max: 1,
        }),
    }
}

/// Resolves the server bind address from `BIND_ADDR` (highest precedence) or `APP_HOST`/`APP_PORT`.
pub fn parse_bind_env(
    bind_addr: Option<&str>,
    app_host: Option<&str>,
    app_port: Option<&str>,
) -> Result<SocketAddr, ServerControlError> {
    if let Some(raw_bind) = bind_addr {
        let trimmed = raw_bind.trim();
        if !trimmed.is_empty() {
            return trimmed
                .parse::<SocketAddr>()
                .map_err(|_| ServerControlError::InvalidConfig {
                    field: "bind_addr",
                    actual: 0,
                    min: 1,
                    max: 1,
                });
        }
    }

    let host = match app_host.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw_host) => {
            raw_host
                .parse::<IpAddr>()
                .map_err(|_| ServerControlError::InvalidConfig {
                    field: "app_host",
                    actual: 0,
                    min: 1,
                    max: 1,
                })?
        }
        None => IpAddr::V4(Ipv4Addr::LOCALHOST),
    };

    let port = match app_port.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw_port) => {
            let parsed = raw_port.parse::<u16>().map_err(|_| {
                let actual = raw_port.parse::<u64>().unwrap_or(0);
                ServerControlError::InvalidConfig {
                    field: "app_port",
                    actual,
                    min: 1,
                    max: u64::from(u16::MAX),
                }
            })?;
            if parsed == 0 {
                return Err(ServerControlError::InvalidConfig {
                    field: "app_port",
                    actual: 0,
                    min: 1,
                    max: u64::from(u16::MAX),
                });
            }
            parsed
        }
        None => DEFAULT_APP_PORT,
    };

    Ok(SocketAddr::new(host, port))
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
