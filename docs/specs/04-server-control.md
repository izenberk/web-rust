# Spec 04: Control Plane Server, Dual-Runtime Isolation & Multiplayer Queue

## 1. Metadata & Ownership Mode
- **Target Paths:** `Cargo.toml` (add workspace member + approved server dependencies), `crates/server-control/`
- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (implement strictly from `LOCKED` spec + Rust concept walkthrough for human review)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (`LOCKED`) + [01-protocol-schema.md](01-protocol-schema.md) (`LOCKED`) + [02-telemetry-alloc.md](02-telemetry-alloc.md) (`LOCKED`) + [03-lab-loadtest.md](03-lab-loadtest.md) (`LOCKED`) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies (`Cargo.toml` / `crates/server-control`):**
  - `axum` (`version = "0.8"`, `default-features = false`, `features = ["ws", "tokio", "http1"]`) — HTTP/WS server & routing
  - `tokio` (`version = "1"`, `features = ["rt-multi-thread", "macros", "sync", "time", "net", "signal"]`) — isolated `rt-control` & `rt-workload` runtimes, channels, timers, shutdown
  - `futures-util` (`version = "0.3"`, `default-features = false`, `features = ["sink", "std"]`) — WebSocket `SplitSink`/`SplitStream`
  - `tracing` (`version = "0.1"`), `tracing-subscriber` (`version = "0.3"`, `features = ["env-filter"]`) — structured logs & bounded Live Trace forwarding layer
  - Dev-only (`[dev-dependencies]`): `tokio-tungstenite` (`version = "0.26"`) — real-TCP WebSocket integration & backpressure test client
  - Existing workspace dependencies: `thiserror`, `serde`, `serde_json`; path deps: `protocol-schema`, `telemetry-alloc`, `lab-loadtest`

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - Dual independent Tokio runtimes (`rt-control` for Axum HTTP/WS, 100 ms HUD ticker, queue/rate-limiter, trace hub; `rt-workload` with `1` worker + `1` blocking thread for `LoadArena::run_job`) plus an independent `rt-control` `5_000 ms` `StopSignal::trigger_timeout()` watchdog.
  - Pure synchronous core (`ip`, `scheduler`): zero-dependency `IpCidr` parser + fail-closed trusted-proxy IP extraction, single active job slot, FIFO queue (`<= 32`), per-IP fairness (`<= 1` active/queued job), bounded per-IP rate limiter (`1` job / `5_000 ms`, max `4_096` entries), global (`<= 200`) & per-IP (`<= 5`) connection caps, and disconnect-on-queue cancellation (active runs finish for spectators).
  - Async I/O shell (`hub`, `ws`, `telemetry`, `trace`, `server`, `main`): `GET /`, `GET /healthz`, `GET /ws`; `16 KiB` transport frame cap; split priority mailbox (`watch` latest-wins for `TelemetryTick`, `LoadProgress`, and queue generation + bounded `mpsc(64)` for discrete replies/`LoadCompleted` + bounded `broadcast(128)` for `TraceEvent`); `10 s` sustained slow/unresponsive viewer cutoff; `#[global_allocator] TrackingAllocator` in `src/main.rs`.
- **Explicit Non-Goals (Deferred):**
  - Static UI bundling (`rust-embed`, `tower-http`, `web-ui/`) (`05-web-ui-mvp`).
  - Docker/cgroup limits & TLS reverse-proxy packaging (Phase 1 deployment spec).
  - Phase 2/3 labs (`lab-sympathy`, `lab-storage`, `lab-consensus`) and authentication/persistence.

## 3. Public Contracts & Constants

### Compile-Time Upper Bounds
```rust
pub const MAX_CONCURRENT_VIEWERS: usize = 200;
pub const MAX_CONNECTIONS_PER_IP: usize = 5;
pub const MAX_QUEUE_DEPTH: usize = protocol_schema::MAX_QUEUE_DEPTH as usize; // 32
pub const JOB_RATE_LIMIT_MS: u64 = 5_000;
pub const MAX_RATE_LIMIT_ENTRIES: usize = 4_096;
pub const TELEMETRY_INTERVAL_MS: u64 = 100;
pub const SLOW_VIEWER_TIMEOUT_MS: u64 = 10_000;
pub const CONTROL_MAILBOX_CAPACITY: usize = 64;
pub const TRACE_BROADCAST_CAPACITY: usize = 128;
pub const WORKLOAD_DISPATCH_CAPACITY: usize = 1;
pub const MAX_TRUSTED_PROXIES: usize = 64;
pub const MAX_XFF_HOPS: usize = 16;
pub const MAX_HEADER_VALUE_BYTES: usize = 1_024;
pub const MAX_CONSECUTIVE_PROTOCOL_ERRORS: u8 = 5;
pub const CONTROL_RT_MAX_THREADS: usize = 2;
pub const WORKLOAD_RT_WORKER_THREADS: usize = 1;
pub const WORKLOAD_RT_MAX_BLOCKING_THREADS: usize = 1;
```

### Public Types, Errors & Signatures
```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServerControlError {
    InvalidConfig { field: &'static str, actual: u64, min: u64, max: u64 },
    InvalidCidr { index: usize },
    TooManyTrustedProxies { actual: usize, max: usize },
    ArenaInit(#[from] lab_loadtest::LoadTestError),
    RuntimeBuildFailed { name: &'static str },
    BindFailed { addr: SocketAddr },
    ServeFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpCidr { /* masked IpAddr + prefix_len: u8 */ }
impl IpCidr {
    pub fn parse(input: &str) -> Result<Self, ServerControlError>;
    pub fn contains(&self, ip: IpAddr) -> bool;
}
pub fn extract_client_ip(
    peer: IpAddr, xff: Option<&str>, x_real_ip: Option<&str>, trusted: &[IpCidr],
) -> IpAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,          // default 127.0.0.1:8080
    pub trusted_proxies: Vec<IpCidr>,   // default [127.0.0.1/32, ::1/128], len <= MAX_TRUSTED_PROXIES
    pub runner: RunnerConfig,           // default RunnerConfig::default()
    pub max_viewers: usize,             // [1..=MAX_CONCURRENT_VIEWERS], default 200
    pub max_connections_per_ip: usize,  // [1..=MAX_CONNECTIONS_PER_IP], default 5
    pub max_queue_depth: usize,         // [1..=MAX_QUEUE_DEPTH], default 32
    pub rate_limit_ms: u64,             // [100..=60_000], default 5_000
    pub telemetry_interval_ms: u64,     // [10..=5_000], default 100
    pub slow_viewer_timeout_ms: u64,    // [100..=60_000], default 10_000
    pub control_worker_threads: usize,  // [1..=CONTROL_RT_MAX_THREADS], default (cpus).clamp(1, 2)
}
impl ServerConfig {
    pub fn validate(&self) -> Result<(), ServerControlError>;
    pub fn from_env() -> Result<Self, ServerControlError>;
}

// Pure synchronous scheduler core (injectable monotonic now_ms: u64)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionId(pub u64);
pub enum ConnectionRejectReason { ServerFull, PerIpLimitReached }
pub struct QueuedJob { pub job_id: u64, pub owner_conn: ConnectionId, pub owner_ip: IpAddr, pub job: ValidatedLoadJob }
pub enum SubmitOutcome {
    StartedImmediately { job: QueuedJob },
    Queued { job_id: u64, queue_position: u16 },
    Rejected { code: RejectionCode, retry_after_ms: Option<u32> },
}
pub enum CancelOutcome { Cancelled { job_id: u64 }, Rejected { code: RejectionCode } }
pub struct Scheduler { /* active slot, VecDeque<QueuedJob>, conn/IP counters, bounded rate-limit map */ }
impl Scheduler {
    pub fn new(max_viewers: usize, max_conns_per_ip: usize, max_queue_depth: usize, rate_limit_ms: u64) -> Self;
    pub fn register_connection(&mut self, ip: IpAddr) -> Result<ConnectionId, ConnectionRejectReason>;
    pub fn unregister_connection(&mut self, conn_id: ConnectionId) -> Option<u64>;
    pub fn submit_job(&mut self, conn_id: ConnectionId, ip: IpAddr, job: ValidatedLoadJob, now_ms: u64) -> SubmitOutcome;
    pub fn cancel_queued_job(&mut self, ip: IpAddr, job_id: u64) -> CancelOutcome;
    pub fn complete_active_job(&mut self, job_id: u64) -> Option<QueuedJob>;
    pub fn queue_status_for(&self, ip: IpAddr) -> QueueStatusSnapshot;
    pub fn connected_peers(&self) -> u32;
}

// Async shell entry points
pub type AllocSnapshotFn = Arc<dyn Fn() -> AllocSnapshot + Send + Sync>;
pub struct DualRuntime { pub control: tokio::runtime::Runtime, pub workload: tokio::runtime::Runtime }
impl DualRuntime { pub fn build(config: &ServerConfig) -> Result<Self, ServerControlError>; }
pub struct RunningServer { pub local_addr: SocketAddr, /* shutdown + join handle */ }
impl RunningServer {
    pub async fn spawn(
        config: ServerConfig, arena: Arc<LoadArena>, alloc_snapshot: AllocSnapshotFn,
        workload_handle: tokio::runtime::Handle, trace_tx: broadcast::Sender<TraceLogEvent>,
    ) -> Result<Self, ServerControlError>;
    pub async fn shutdown(self);
}
```
*Ownership justification:* `extract_client_ip` and `IpCidr::parse` borrow `&str`/`&[IpCidr]` with zero heap allocation; `ServerConfig.trusted_proxies` is startup-owned (`<= 64` entries); `RunningServer` shares `Arc<LoadArena>` and `AllocSnapshotFn` across tasks; each WS writer owns one reusable `Vec<u8>` (`<= MAX_SERVER_FRAME_BYTES`) for `encode_server_frame`.

## 4. Data Layout / Execution Mechanics
- **Trusted-Proxy Client IP Extraction (`ip.rs`):**
  1. If `peer` does **not** match any `IpCidr` in `trusted`, immediately return `peer` (ignore all headers).
  2. Otherwise, if `X-Forwarded-For` is present and `len <= MAX_HEADER_VALUE_BYTES`, split by `,` from right to left (inspecting at most `MAX_XFF_HOPS` entries); return the first valid `IpAddr` NOT in `trusted` (skipping malformed or trusted hops).
  3. Else if `X-Real-IP` (`len <= MAX_HEADER_VALUE_BYTES`) parses as `IpAddr`, return it. Else return `peer`.
- **Scheduler State Machine (`scheduler.rs`):**
  - `Idle + SubmitLoadJob(valid)` → check fairness (`ClientAlreadyQueued`), check rate limit (`RateLimited { retry_after_ms: Some(rem) }`), assign monotonic `job_id` (`<= MAX_SAFE_JS_INT`, else `ServerBusy`), record `rate_limit[ip] = now_ms`, occupy active slot → `Active` + `StartedImmediately`.
  - `Active + SubmitLoadJob(valid)` → same fairness & rate-limit checks; if `waiting.len() >= max_queue_depth` → `Rejected(QueueFull)` (does NOT consume rate limit); else push FIFO → `Queued { job_id, queue_position: waiting.len() }`.
  - `Any + CancelQueuedJob(job_id)` → if `waiting` contains `(job_id, owner_ip == ip)` remove it → `Cancelled`; else (active/missing/other IP) → `Rejected(JobNotCancellable)`.
  - `Any + Disconnect(conn_id)` → decrement global & per-IP connection counts; if `waiting` contains `owner_conn == conn_id` remove it and return `Some(job_id)`; if `active` has `owner_conn == conn_id`, keep active job running for spectators (`None`).
  - `Active + CompleteActiveJob(job_id)` → clear active slot; pop next FIFO `QueuedJob` (if any) into active slot and return `Some(next)`.
  - **Rate-Limit Table Bound:** Before inserting a new IP when `len >= MAX_RATE_LIMIT_ENTRIES`, purge entries with `now_ms.saturating_sub(last_ms) >= rate_limit_ms`; if still at cap, evict the oldest entry so memory stays strictly `O(MAX_RATE_LIMIT_ENTRIES)`.
- **Dual-Runtime Execution & Watchdog (`runtime.rs`, `hub.rs`):**
  - `rt-control` (`control_worker_threads <= 2`) hosts Axum, 100 ms `TelemetryTick` interval (`MissedTickBehavior::Skip`, clamping all `u64` fields `<= MAX_SAFE_JS_INT`), and the workload coordinator task.
  - `rt-workload` (`1` async worker, `max_blocking_threads = 1`) executes `LoadArena::run_job` inside `workload_handle.spawn_blocking`. Its synchronous `on_progress` callback calls `progress_tx.send_replace(Some(tick))` (non-blocking latest-wins).
  - For each active run, `rt-control` spawns an independent watchdog sleeping `runner.hard_timeout_ms` that invokes `stop.trigger_timeout()` (or `stop.cancel()` on server shutdown), guaranteeing cooperative preemption even under workload CPU saturation.
- **Per-Viewer WS Loop & Slow-Consumer Enforcement (`ws.rs`):**
  - Upgrade gate calls `scheduler.register_connection(client_ip)` **before** WS handshake (`503` if `ServerFull`, `429` if `PerIpLimitReached`) wrapped in an RAII `ConnectionGuard` so aborted upgrades never leak slots.
  - Axum WS configured with `max_message_size(MAX_CLIENT_FRAME_BYTES)` and `max_frame_size(MAX_CLIENT_FRAME_BYTES)`.
  - Writer task merges: (a) `direct_rx` (`mpsc(64)` for `Pong`, `JobAccepted`, `JobCancelled`, `JobRejected`, `LoadCompleted`, `ServerError`), (b) `queue_gen_rx` (`watch<u64>`, synthesizes fresh `QueueStatus` via `scheduler.queue_status_for(client_ip)`), (c) `telemetry_rx` (`watch<(u64, Option<TelemetrySnapshot>)>`, latest-wins), (d) `progress_rx` (`watch<(u64, Option<LoadProgressTick>)>`, latest-wins), and (e) `trace_rx` (`broadcast(128)`). Every outgoing frame receives per-connection monotonic `seq` and is encoded via `encode_server_frame` into a reusable `Vec<u8>`.
  - **10 s Slow/Unresponsive Cutoff:** (1) Every `ws_sink.send` is bounded by the remaining `slow_viewer_timeout_ms` deadline; (2) sustained lag (`lag_since` armed whenever telemetry/progress generations skip, `direct_tx` drops on full, `trace_rx` lags, or a send exceeds `telemetry_interval_ms`, and cleared once caught up) disconnects with best-effort `ErrorCode::SlowConsumer` + Close once `elapsed >= slow_viewer_timeout_ms`; (3) server emits WS `Ping` every `slow_viewer_timeout_ms / 2` and disconnects if no client frame/`Pong` arrives within `slow_viewer_timeout_ms`.
- **Bounded Trace Forwarding (`trace.rs`):**
  - Custom `tracing_subscriber::Layer` captures `INFO`/`WARN`/`ERROR` events from workspace crates, truncates `target` (`<= 64 B`) and `message` (`<= 256 B`) on valid UTF-8 char boundaries, and emits via non-blocking `broadcast::Sender::send`.

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Viewer `> 200` global or `> 5` same IP | Pre-upgrade `register_connection` | Reject HTTP `503` / `429` before WS upgrade | `0` WS tasks spawned |
| Spoofed `X-Forwarded-For` from untrusted peer | `trusted_proxies` CIDR check | Ignore headers; enforce limits on peer socket IP | Zero bypass of caps/rate limit |
| Oversized WS frame (`> 16_384 B`) | Axum `max_message_size` + `decode_client_frame` | Reject frame; send `ServerError(FrameTooLarge)` or close | `<= 16 KiB` per frame |
| Repeated malformed/invalid WS frames | `consecutive_errors >= 5` | Send `ServerError` up to 5 times, then close socket | Bounded CPU, drops abuser |
| Rotating-IP submission flood | `MAX_RATE_LIMIT_ENTRIES = 4_096` purge/evict | Evict expired/oldest entries; cap map size | Fixed `O(4_096)` memory |
| Queue saturation (`32` waiting) | `waiting.len() >= max_queue_depth` | Immediate `JobRejected(QueueFull)`; never evict | `<= 32` queued jobs |
| Duplicate job / rapid resubmit per IP | Fairness + `5_000 ms` rate-limit check | Immediate `JobRejected(ClientAlreadyQueued \| RateLimited)` | `<= 1` job per IP |
| Slow or dead TCP viewer | Send timeout + sustained-lag clock + WS Ping | Drop stale ticks; disconnect after `slow_viewer_timeout_ms` | Other viewers unaffected; `<= 64 KiB` buf |
| Requester disconnects queued vs active | `ConnectionGuard::drop` + `owner_conn` check | Cancel queued job; keep active job running for spectators | Zero phantom queued jobs |
| Workload panic / `LoadTestError` | `spawn_blocking` `JoinError` / `Err` match | Clear active slot via RAII, log error, advance queue | Zero wedged slot, no process crash |

## 6. Falsifiable Acceptance Oracles
1. **Trusted Proxy & CIDR Extraction:** Untrusted peer `203.0.113.5` sending `X-Forwarded-For: 1.2.3.4` resolves to `203.0.113.5`; trusted peer `127.0.0.1` sending `X-Forwarded-For: 198.51.100.7, 127.0.0.1` resolves to `198.51.100.7`; malformed/oversized XFF falls back safely without panicking.
2. **Connection Caps & Upgrade Leak Safety:** `max_connections_per_ip = 5` accepts 5 WS connections from one IP and rejects the 6th with HTTP `429`; `max_viewers` rejects `(max + 1)`th across distinct IPs with HTTP `503`; closing a connection immediately frees its slot.
3. **Multiplayer Queue, Fairness & Rate Limit:** With `max_queue_depth = 32`, submitting 1 active + 32 waiting jobs from distinct IPs succeeds with exact `queue_position` `0..=32`, the 34th receives `JobRejected(QueueFull)`, a second job from an IP with an active/queued job receives `JobRejected(ClientAlreadyQueued)`, and a resubmit within `rate_limit_ms` after completion receives `JobRejected(RateLimited { retry_after_ms: Some(r) })` with `r > 0`.
4. **Rate-Limit Table Bound:** Inserting `10_000` distinct IPs into `Scheduler` keeps internal rate-limit map length `<= MAX_RATE_LIMIT_ENTRIES` (`4_096`) with zero panics.
5. **Disconnect Semantics (Queued vs Active):** Disconnecting the owner of a queued job immediately removes it from the queue and shifts subsequent spectators' `QueueStatus`; disconnecting the owner of an active job lets the run finish and delivers `LoadCompleted` to remaining spectators.
6. **Explicit Cancellation Gate:** `CancelQueuedJob` by the owning IP removes the queued job and replies `JobCancelled`; cancelling an active job or another IP's job replies `JobRejected(JobNotCancellable)`.
7. **Dual-Runtime Control-Plane Isolation:** While a `1_000 ms` `ContentionMutex` job executes on `rt-workload` (`concurrency = 64`), a connected spectator continues receiving `TelemetryTick` frames (`<= 300 ms` max inter-tick gap) and `Ping -> Pong` replies (`< 200 ms` RTT), and receives `LoadProgress` followed by `LoadCompleted` passing `validate_server_envelope`.
8. **Hard Timeout Watchdog:** Configuring `runner.hard_timeout_ms = 250` and submitting a `5_000 ms` job terminates within `< 800 ms` with `LoadCompleted.terminated_reason == RunTerminationReason::TimeoutClamped`.
9. **Slow/Unresponsive Viewer Isolation:** With `slow_viewer_timeout_ms = 400`, a client that stops reading/responding is disconnected by the server within `< 1_500 ms` while a healthy concurrent viewer continues receiving uninterrupted `TelemetryTick` and `LoadCompleted` frames.
10. **Hostile Ingress & Graceful Shutdown:** Oversized (`> 16 KiB`), invalid UTF-8, unknown-field, wrong-version, and out-of-bounds WS frames never panic and return structured `ServerError` (disconnecting after 5 consecutive errors); calling `RunningServer::shutdown()` cancels any active run cooperatively and terminates cleanly.
