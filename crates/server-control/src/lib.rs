//! Control Plane HTTP/WebSocket server, dual-runtime isolation, and fair multiplayer job queue.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod admin_auth;
pub mod admin_routes;
pub mod assets;
pub mod config;
pub mod editorial;
pub mod error;
pub mod hub;
pub mod ip;
pub mod raft_worker;
pub mod runtime;
pub mod scheduler;
pub mod server;
pub mod trace;
pub mod wal_worker;
pub mod ws;

/// Maximum concurrent connected WebSocket viewers globally.
pub const MAX_CONCURRENT_VIEWERS: usize = 200;

/// Maximum concurrent WebSocket connections per canonical client IP.
pub const MAX_CONNECTIONS_PER_IP: usize = 5;

/// Maximum waiting jobs in the global multiplayer Load Arena queue.
pub const MAX_QUEUE_DEPTH: usize = protocol_schema::MAX_QUEUE_DEPTH as usize;

/// Default per-IP job submission cooldown in milliseconds (`5 seconds`).
pub const JOB_RATE_LIMIT_MS: u64 = 5_000;

/// Hard entry cap on the per-IP rate-limiter map to prevent rotating-IP OOM.
pub const MAX_RATE_LIMIT_ENTRIES: usize = 4_096;

/// Default Always-On Runtime HUD telemetry broadcast cadence (`100 ms`).
pub const TELEMETRY_INTERVAL_MS: u64 = 100;

/// Default sustained lag / unresponsiveness cutoff for slow viewers (`10 seconds`).
pub const SLOW_VIEWER_TIMEOUT_MS: u64 = 10_000;

/// Per-viewer bounded discrete control/lifecycle channel capacity.
pub const CONTROL_MAILBOX_CAPACITY: usize = 64;

/// Global bounded broadcast ring capacity for Live Trace Drawer events.
pub const TRACE_BROADCAST_CAPACITY: usize = 128;

/// Bounded dispatch channel capacity from `rt-control` to `rt-workload`.
pub const WORKLOAD_DISPATCH_CAPACITY: usize = 1;

/// Maximum number of configured trusted reverse-proxy CIDR entries.
pub const MAX_TRUSTED_PROXIES: usize = 64;

/// Maximum number of comma-separated hops inspected in `X-Forwarded-For`.
pub const MAX_XFF_HOPS: usize = 16;

/// Maximum forwarding header byte length parsed before failing closed.
pub const MAX_HEADER_VALUE_BYTES: usize = 1_024;

/// Consecutive client protocol errors before closing an abusive connection.
pub const MAX_CONSECUTIVE_PROTOCOL_ERRORS: u8 = 5;

/// Upper bound on `rt-control` Tokio worker threads for 1-2 core VPS headroom.
pub const CONTROL_RT_MAX_THREADS: usize = 2;

/// Number of async worker threads in the isolated `rt-workload` runtime.
pub const WORKLOAD_RT_WORKER_THREADS: usize = 1;

/// Number of blocking coordinator threads in `rt-workload` (1 active heavy benchmark + 1 WAL I/O).
pub const WORKLOAD_RT_MAX_BLOCKING_THREADS: usize = 2;

/// Bounded request channel capacity for the dedicated serialized WAL I/O worker lane.
pub const WAL_CHANNEL_CAPACITY: usize = 32;

/// Per-IP cooldown for Binary WAL disk appends (`1,000 ms`).
pub const WAL_WRITE_RATE_LIMIT_MS: u64 = 1_000;

/// Per-IP cooldown for Binary WAL lookups, frame inspections, and fault simulations (`250 ms`).
pub const WAL_READ_RATE_LIMIT_MS: u64 = 250;

/// Bounded request channel capacity for the dedicated serialized Raft Consensus worker lane.
pub const RAFT_CHANNEL_CAPACITY: usize = 32;

/// Live Raft cluster broadcast cadence when `>= 1` viewer is connected (`100 ms` / `10 Hz`).
pub const RAFT_BROADCAST_INTERVAL_MS: u64 = 100;

/// Per-IP cooldown for live Raft chaos/propose actions (`500 ms`).
pub const RAFT_ACTION_RATE_LIMIT_MS: u64 = 500;

/// Per-IP cooldown for shared Raft cluster resets (`2,000 ms`).
pub const RAFT_RESET_RATE_LIMIT_MS: u64 = 2_000;

/// Per-IP cooldown for private isolated deterministic Raft replays (`1,000 ms`).
pub const RAFT_REPLAY_RATE_LIMIT_MS: u64 = 1_000;

/// Maximum permitted relative URL path byte length for embedded static UI assets.
pub const MAX_ASSET_PATH_BYTES: usize = 256;

/// Default TCP port used when neither `BIND_ADDR` nor `APP_PORT` is set.
pub const DEFAULT_APP_PORT: u16 = 8080;

pub use admin_auth::{ADMIN_COOKIE_NAME, AdminAuthConfig, AdminAuthVerdict};
pub use assets::{
    CONTENT_SECURITY_POLICY, DOWNLOADS_PREFIX, EmbeddedUiAssets, SPA_ROUTE_PATHS,
    build_index_response, cache_control_for_path, content_disposition_for_path,
    content_type_for_path, sanitize_asset_path, serve_embedded_asset, serve_embedded_index,
};
pub use config::{ServerConfig, parse_bind_env};
pub use editorial::{ADMIN_CSP, EDITORIAL_CSP};
pub use error::ServerControlError;
pub use hub::{AllocSnapshotFn, ControlHub};
pub use ip::{ForwardingHeaders, IpCidr, extract_client_ip, extract_client_ip_from_headers};
pub use raft_worker::{RaftCommand, RaftLimitKind, RaftRateLimiter, RaftWorkItem};
pub use runtime::DualRuntime;
pub use scheduler::{
    CancelOutcome, ConnectionId, ConnectionRejectReason, QueuedJob, Scheduler, SubmitOutcome,
    WorkloadJob,
};
pub use server::RunningServer;
pub use trace::{TraceForwardLayer, new_trace_channel};
pub use wal_worker::{WalCommand, WalRateLimiter, WalWorkItem};
