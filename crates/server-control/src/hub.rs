//! Control Plane shared hub: telemetry broadcaster, viewer registry, and workload coordinator.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use arc_swap::ArcSwap;
use content_store::ContentStore;
use lab_loadtest::{LoadArena, StopSignal};
use lab_sympathy::{
    SYMPATHY_MAX_WORKER_THREADS, SYMPATHY_PROGRESS_INTERVAL_MS, SympathyArena,
    SympathyRunnerConfig,
    config::{MIN_PER_HALF_TIMEOUT_MS, MIN_PROGRESS_INTERVAL_MS},
};
use protocol_schema::{
    LoadProgressTick, MAX_SAFE_JS_INT, QueueStatusSnapshot, RaftStateSnapshot, RejectionCode,
    SYMPATHY_HALF_TIMEOUT_MS, SYMPATHY_MIN_THREADS, ServerMessage, SympathyProgressTick,
    TelemetrySnapshot, TraceLogEvent, ValidatedLoadJob, ValidatedSympathyJob, WalStateSnapshot,
};
use telemetry_alloc::{AllocSnapshot, read_process_rss_bytes};
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tokio::time::MissedTickBehavior;

use crate::admin_auth::AdminAuthConfig;
use crate::config::ServerConfig;
use crate::raft_worker::{RaftCommand, RaftRateLimiter, RaftWorkItem};
use crate::scheduler::{
    CancelOutcome, ConnectionId, ConnectionRejectReason, QueuedJob, Scheduler, SubmitOutcome,
    WorkloadJob,
};
use crate::wal_worker::{WalCommand, WalRateLimiter, WalWorkItem};
use crate::{RAFT_CHANNEL_CAPACITY, WAL_CHANNEL_CAPACITY, WORKLOAD_DISPATCH_CAPACITY};

/// Injectable lock-free heap snapshot provider (wraps [`telemetry_alloc::TrackingAllocator::snapshot`]).
pub type AllocSnapshotFn = Arc<dyn Fn() -> AllocSnapshot + Send + Sync>;

struct ViewerHandle {
    direct_tx: mpsc::Sender<ServerMessage>,
    mailbox_dropped: Arc<AtomicBool>,
}

/// Shared Control Plane state bridging HTTP/WebSocket handlers, the 100 ms HUD ticker,
/// and the isolated `rt-workload` execution coordinator.
pub struct ControlHub {
    config: ServerConfig,
    arena: Arc<LoadArena>,
    sympathy_arena: Arc<SympathyArena>,
    content_store: Arc<ContentStore>,
    alloc_snapshot: AllocSnapshotFn,
    start_instant: Instant,
    scheduler: Mutex<Scheduler>,
    viewers: Mutex<HashMap<ConnectionId, ViewerHandle>>,
    active_stop: Mutex<Option<Arc<StopSignal>>>,
    active_workload_tasks: AtomicU32,
    telemetry_tx: watch::Sender<(u64, Option<TelemetrySnapshot>)>,
    progress_tx: watch::Sender<(u64, Option<LoadProgressTick>)>,
    sympathy_progress_tx: watch::Sender<(u64, Option<SympathyProgressTick>)>,
    wal_snapshot: Arc<ArcSwap<WalStateSnapshot>>,
    wal_snapshot_tx: watch::Sender<(u64, WalStateSnapshot)>,
    wal_tx: mpsc::Sender<WalWorkItem>,
    wal_rate_limiter: Mutex<WalRateLimiter>,
    raft_snapshot: Arc<ArcSwap<RaftStateSnapshot>>,
    raft_snapshot_tx: watch::Sender<(u64, RaftStateSnapshot)>,
    raft_tx: mpsc::Sender<RaftWorkItem>,
    raft_rate_limiter: Mutex<RaftRateLimiter>,
    viewers_active_tx: watch::Sender<bool>,
    queue_gen_tx: watch::Sender<u64>,
    trace_tx: broadcast::Sender<TraceLogEvent>,
    dispatch_tx: mpsc::Sender<QueuedJob>,
    shutdown_rx: watch::Receiver<bool>,
}

impl ControlHub {
    /// Constructs a new [`ControlHub`] and returns the bounded workload dispatch, WAL I/O,
    /// and Raft Consensus receivers consumed by `run_workload_coordinator`, `run_wal_worker`,
    /// and `run_raft_worker`.
    #[must_use]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn new(
        config: ServerConfig,
        arena: Arc<LoadArena>,
        sympathy_arena: Arc<SympathyArena>,
        content_store: Arc<ContentStore>,
        initial_wal_snapshot: WalStateSnapshot,
        initial_raft_snapshot: RaftStateSnapshot,
        alloc_snapshot: AllocSnapshotFn,
        trace_tx: broadcast::Sender<TraceLogEvent>,
        shutdown_rx: watch::Receiver<bool>,
    ) -> (
        Arc<Self>,
        mpsc::Receiver<QueuedJob>,
        mpsc::Receiver<WalWorkItem>,
        mpsc::Receiver<RaftWorkItem>,
        watch::Receiver<bool>,
    ) {
        let scheduler = Scheduler::new(
            config.max_viewers,
            config.max_connections_per_ip,
            config.max_queue_depth,
            config.rate_limit_ms,
        );
        let (telemetry_tx, _) = watch::channel((0u64, None));
        let (progress_tx, _) = watch::channel((0u64, None));
        let (sympathy_progress_tx, _) = watch::channel((0u64, None));
        let wal_snapshot = Arc::new(ArcSwap::from_pointee(initial_wal_snapshot.clone()));
        let (wal_snapshot_tx, _) = watch::channel((0u64, initial_wal_snapshot));
        let (wal_tx, wal_rx) = mpsc::channel(WAL_CHANNEL_CAPACITY);
        let raft_snapshot = Arc::new(ArcSwap::from_pointee(initial_raft_snapshot.clone()));
        let (raft_snapshot_tx, _) = watch::channel((0u64, initial_raft_snapshot));
        let (raft_tx, raft_rx) = mpsc::channel(RAFT_CHANNEL_CAPACITY);
        let (viewers_active_tx, viewers_active_rx) = watch::channel(false);
        let (queue_gen_tx, _) = watch::channel(0u64);
        let (dispatch_tx, dispatch_rx) = mpsc::channel(WORKLOAD_DISPATCH_CAPACITY);

        let hub = Arc::new(Self {
            config,
            arena,
            sympathy_arena,
            content_store,
            alloc_snapshot,
            start_instant: Instant::now(),
            scheduler: Mutex::new(scheduler),
            viewers: Mutex::new(HashMap::new()),
            active_stop: Mutex::new(None),
            active_workload_tasks: AtomicU32::new(0),
            telemetry_tx,
            progress_tx,
            sympathy_progress_tx,
            wal_snapshot,
            wal_snapshot_tx,
            wal_tx,
            wal_rate_limiter: Mutex::new(WalRateLimiter::default()),
            raft_snapshot,
            raft_snapshot_tx,
            raft_tx,
            raft_rate_limiter: Mutex::new(RaftRateLimiter::default()),
            viewers_active_tx,
            queue_gen_tx,
            trace_tx,
            dispatch_tx,
            shutdown_rx,
        });

        (hub, dispatch_rx, wal_rx, raft_rx, viewers_active_rx)
    }

    /// Returns a reference to the validated server configuration.
    #[must_use]
    pub const fn config(&self) -> &ServerConfig {
        &self.config
    }

    /// Returns a shared handle to the lock-free Markdown `ContentStore`.
    #[must_use]
    pub fn content_store(&self) -> &Arc<ContentStore> {
        &self.content_store
    }

    /// Returns the canonical site origin string (no trailing slash).
    #[must_use]
    pub fn site_origin(&self) -> &str {
        &self.config.site_origin
    }

    /// Returns the optional owner admin authentication configuration (`None` = disabled).
    #[must_use]
    pub fn admin_auth(&self) -> Option<&AdminAuthConfig> {
        self.config.admin_auth.as_ref()
    }

    /// Monotonic milliseconds elapsed since hub creation (immune to wall-clock jumps).
    #[must_use]
    pub fn uptime_ms(&self) -> u64 {
        self.start_instant
            .elapsed()
            .as_millis()
            .min(u128::from(MAX_SAFE_JS_INT)) as u64
    }

    /// Current Unix timestamp in milliseconds clamped to `MAX_SAFE_JS_INT`.
    #[must_use]
    pub fn now_unix_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis().min(u128::from(MAX_SAFE_JS_INT)) as u64)
    }

    /// Reserves a connection slot prior to WebSocket upgrade.
    pub fn reserve_connection(&self, ip: IpAddr) -> Result<ConnectionId, ConnectionRejectReason> {
        let mut sched = lock_unpoisoned(&self.scheduler);
        sched.register_connection(ip)
    }

    /// Registers a viewer's discrete outbound mailbox after WebSocket upgrade succeeds.
    pub fn attach_viewer(
        &self,
        conn_id: ConnectionId,
        direct_tx: mpsc::Sender<ServerMessage>,
        mailbox_dropped: Arc<AtomicBool>,
    ) {
        {
            let mut viewers = lock_unpoisoned(&self.viewers);
            viewers.insert(
                conn_id,
                ViewerHandle {
                    direct_tx,
                    mailbox_dropped,
                },
            );
            let _ = self.viewers_active_tx.send_if_modified(|active| {
                if !*active {
                    *active = true;
                    true
                } else {
                    false
                }
            });
        }
        self.bump_queue_gen();
    }

    /// Releases a viewer slot, cancels any queued job owned by `conn_id`, and notifies spectators.
    pub fn release_connection(&self, conn_id: ConnectionId) {
        {
            let mut viewers = lock_unpoisoned(&self.viewers);
            viewers.remove(&conn_id);
            let has_viewers = !viewers.is_empty();
            let _ = self.viewers_active_tx.send_if_modified(|active| {
                if *active != has_viewers {
                    *active = has_viewers;
                    true
                } else {
                    false
                }
            });
        }

        let cancelled_job = {
            let mut sched = lock_unpoisoned(&self.scheduler);
            sched.unregister_connection(conn_id)
        };

        if let Some(job_id) = cancelled_job {
            tracing::info!(
                job_id,
                conn_id = conn_id.0,
                "cancelled queued job after requester disconnected"
            );
        }

        self.bump_queue_gen();
    }

    /// Submits a validated Load Arena job on behalf of `(conn_id, ip)`.
    pub fn handle_submit(
        &self,
        conn_id: ConnectionId,
        ip: IpAddr,
        job: ValidatedLoadJob,
    ) -> SubmitOutcome {
        self.handle_submit_workload(conn_id, ip, WorkloadJob::Load(job))
    }

    /// Submits a validated Mechanical Sympathy Lab job on behalf of `(conn_id, ip)`.
    pub fn handle_submit_sympathy(
        &self,
        conn_id: ConnectionId,
        ip: IpAddr,
        job: ValidatedSympathyJob,
    ) -> SubmitOutcome {
        self.handle_submit_workload(conn_id, ip, WorkloadJob::Sympathy(job))
    }

    fn handle_submit_workload(
        &self,
        conn_id: ConnectionId,
        ip: IpAddr,
        job: WorkloadJob,
    ) -> SubmitOutcome {
        if *self.shutdown_rx.borrow() {
            self.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::ServerBusy,
                    retry_after_ms: None,
                },
            );
            return SubmitOutcome::Rejected {
                code: RejectionCode::ServerBusy,
                retry_after_ms: None,
            };
        }

        let now_ms = self.uptime_ms();
        let outcome = {
            let mut sched = lock_unpoisoned(&self.scheduler);
            sched.submit_workload_job(conn_id, ip, job, now_ms)
        };

        match outcome {
            SubmitOutcome::StartedImmediately { job: queued } => {
                // Atomically reserve the dispatch channel slot BEFORE emitting `JobAccepted`
                // so a shutdown/dispatch failure never emits a phantom acceptance.
                match self.dispatch_tx.try_reserve() {
                    Ok(permit) => {
                        self.send_direct(
                            conn_id,
                            ServerMessage::JobAccepted {
                                job_id: queued.job_id,
                                queue_position: 0,
                            },
                        );
                        permit.send(queued);
                        tracing::info!(
                            job_id = queued.job_id,
                            job = ?queued.job,
                            "workload job started immediately"
                        );
                        self.bump_queue_gen();
                        outcome
                    }
                    Err(_) => {
                        let mut sched = lock_unpoisoned(&self.scheduler);
                        sched.rollback_active_job(queued.job_id);
                        drop(sched);
                        self.send_direct(
                            conn_id,
                            ServerMessage::JobRejected {
                                code: RejectionCode::ServerBusy,
                                retry_after_ms: None,
                            },
                        );
                        self.bump_queue_gen();
                        SubmitOutcome::Rejected {
                            code: RejectionCode::ServerBusy,
                            retry_after_ms: None,
                        }
                    }
                }
            }
            SubmitOutcome::Queued {
                job_id,
                queue_position,
            } => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobAccepted {
                        job_id,
                        queue_position,
                    },
                );
                tracing::info!(job_id, queue_position, "workload job queued");
                self.bump_queue_gen();
                outcome
            }
            SubmitOutcome::Rejected {
                code,
                retry_after_ms,
            } => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code,
                        retry_after_ms,
                    },
                );
                outcome
            }
        }
    }

    /// Attempts to cancel a waiting job owned by `ip`.
    pub fn handle_cancel(&self, conn_id: ConnectionId, ip: IpAddr, job_id: u64) -> CancelOutcome {
        let outcome = {
            let mut sched = lock_unpoisoned(&self.scheduler);
            sched.cancel_queued_job(ip, job_id)
        };

        match outcome {
            CancelOutcome::Cancelled { job_id } => {
                self.send_direct(conn_id, ServerMessage::JobCancelled { job_id });
                tracing::info!(job_id, "queued load job cancelled by owner");
                self.bump_queue_gen();
            }
            CancelOutcome::Rejected { code } => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code,
                        retry_after_ms: None,
                    },
                );
            }
        }

        outcome
    }

    /// Synthesizes a fresh, wire-valid [`QueueStatusSnapshot`] for `ip`.
    #[must_use]
    pub fn queue_status_for(&self, ip: IpAddr) -> QueueStatusSnapshot {
        let sched = lock_unpoisoned(&self.scheduler);
        sched.queue_status_for(ip)
    }

    /// Returns global health summary metrics for `GET /healthz`.
    #[must_use]
    pub fn health_summary(&self) -> (u32, u16, Option<u64>) {
        let sched = lock_unpoisoned(&self.scheduler);
        (
            sched.connected_peers(),
            sched.waiting_len().min(usize::from(u16::MAX)) as u16,
            sched.active_job().map(|j| j.job_id),
        )
    }

    /// Subscribes to latest-wins telemetry snapshots.
    #[must_use]
    pub fn subscribe_telemetry(&self) -> watch::Receiver<(u64, Option<TelemetrySnapshot>)> {
        self.telemetry_tx.subscribe()
    }

    /// Subscribes to latest-wins active Load Arena progress ticks.
    #[must_use]
    pub fn subscribe_progress(&self) -> watch::Receiver<(u64, Option<LoadProgressTick>)> {
        self.progress_tx.subscribe()
    }

    /// Subscribes to latest-wins active Sympathy Lab progress ticks.
    #[must_use]
    pub fn subscribe_sympathy_progress(
        &self,
    ) -> watch::Receiver<(u64, Option<SympathyProgressTick>)> {
        self.sympathy_progress_tx.subscribe()
    }

    /// Returns the latest lock-free Binary WAL snapshot (zero disk I/O on `rt-control`).
    #[must_use]
    pub fn latest_wal_snapshot(&self) -> WalStateSnapshot {
        (**self.wal_snapshot.load()).clone()
    }

    /// Subscribes to latest-wins Binary WAL snapshot updates emitted after committed appends.
    #[must_use]
    pub fn subscribe_wal_snapshot(&self) -> watch::Receiver<(u64, WalStateSnapshot)> {
        self.wal_snapshot_tx.subscribe()
    }

    /// Atomically publishes a fresh Binary WAL snapshot to `ArcSwap` and all `/lab` spectators.
    pub fn publish_wal_snapshot(&self, snapshot: WalStateSnapshot) {
        self.wal_snapshot.store(Arc::new(snapshot.clone()));
        self.wal_snapshot_tx.send_modify(|(generation, slot)| {
            *generation = generation.wrapping_add(1);
            *slot = snapshot;
        });
    }

    /// Validates per-IP WAL cooldown and dispatches a validated WAL command onto the dedicated
    /// serialized WAL I/O worker lane (independent of the 5 s CPU benchmark queue).
    pub fn handle_wal_command(&self, conn_id: ConnectionId, ip: IpAddr, cmd: WalCommand) {
        if *self.shutdown_rx.borrow() {
            self.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::ServerBusy,
                    retry_after_ms: None,
                },
            );
            return;
        }

        let now_ms = self.uptime_ms();
        let is_write = cmd.is_write();
        {
            let limiter = lock_unpoisoned(&self.wal_rate_limiter);
            if let Err(retry_after_ms) = limiter.check(ip, now_ms, is_write) {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::RateLimited,
                        retry_after_ms: Some(retry_after_ms),
                    },
                );
                return;
            }
        }

        match self.wal_tx.try_reserve() {
            Ok(permit) => {
                {
                    let mut limiter = lock_unpoisoned(&self.wal_rate_limiter);
                    limiter.record(ip, now_ms, is_write);
                }
                permit.send(WalWorkItem { conn_id, cmd });
            }
            Err(mpsc::error::TrySendError::Full(())) => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::QueueFull,
                        retry_after_ms: None,
                    },
                );
            }
            Err(mpsc::error::TrySendError::Closed(())) => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::ServerBusy,
                        retry_after_ms: None,
                    },
                );
            }
        }
    }

    /// Returns the latest lock-free Raft cluster snapshot (zero contention on `rt-control`).
    #[must_use]
    pub fn latest_raft_snapshot(&self) -> RaftStateSnapshot {
        (**self.raft_snapshot.load()).clone()
    }

    /// Subscribes to latest-wins Raft snapshot broadcasts (`10 Hz` while viewers are active).
    #[must_use]
    pub fn subscribe_raft_snapshot(&self) -> watch::Receiver<(u64, RaftStateSnapshot)> {
        self.raft_snapshot_tx.subscribe()
    }

    /// Atomically publishes a fresh Raft cluster snapshot to `ArcSwap` and all `/lab` spectators.
    pub fn publish_raft_snapshot(&self, snapshot: RaftStateSnapshot) {
        self.raft_snapshot.store(Arc::new(snapshot.clone()));
        self.raft_snapshot_tx.send_modify(|(generation, slot)| {
            *generation = generation.wrapping_add(1);
            *slot = snapshot;
        });
    }

    /// Validates per-IP Raft cooldown and dispatches a validated Raft command onto the dedicated
    /// serialized consensus worker lane on `rt-workload`.
    pub fn handle_raft_command(&self, conn_id: ConnectionId, ip: IpAddr, cmd: RaftCommand) {
        if *self.shutdown_rx.borrow() {
            self.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::ServerBusy,
                    retry_after_ms: None,
                },
            );
            return;
        }

        let now_ms = self.uptime_ms();
        let kind = cmd.limit_kind();

        // Single atomic critical section prevents TOCTOU cooldown bypass across concurrent
        // connections from the same IP and guarantees we drop `raft_rate_limiter` BEFORE
        // acquiring `viewers` in `send_direct` (strict lock ordering).
        enum RaftReserveOutcome<'a> {
            Reserved(mpsc::Permit<'a, RaftWorkItem>),
            RateLimited(u32),
            QueueFull,
            Closed,
        }

        let outcome = {
            let mut limiter = lock_unpoisoned(&self.raft_rate_limiter);
            match limiter.check(ip, now_ms, kind) {
                Err(retry_after_ms) => RaftReserveOutcome::RateLimited(retry_after_ms),
                Ok(()) => match self.raft_tx.try_reserve() {
                    Ok(permit) => {
                        limiter.record(ip, now_ms, kind);
                        RaftReserveOutcome::Reserved(permit)
                    }
                    Err(mpsc::error::TrySendError::Full(())) => RaftReserveOutcome::QueueFull,
                    Err(mpsc::error::TrySendError::Closed(())) => RaftReserveOutcome::Closed,
                },
            }
        };

        match outcome {
            RaftReserveOutcome::Reserved(permit) => {
                permit.send(RaftWorkItem { conn_id, cmd });
            }
            RaftReserveOutcome::RateLimited(retry_after_ms) => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::RateLimited,
                        retry_after_ms: Some(retry_after_ms),
                    },
                );
            }
            RaftReserveOutcome::QueueFull => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::QueueFull,
                        retry_after_ms: None,
                    },
                );
            }
            RaftReserveOutcome::Closed => {
                self.send_direct(
                    conn_id,
                    ServerMessage::JobRejected {
                        code: RejectionCode::ServerBusy,
                        retry_after_ms: None,
                    },
                );
            }
        }
    }

    /// Subscribes to global queue state generation bumps.
    #[must_use]
    pub fn subscribe_queue_gen(&self) -> watch::Receiver<u64> {
        self.queue_gen_tx.subscribe()
    }

    /// Subscribes to the bounded Live Trace broadcast ring.
    #[must_use]
    pub fn subscribe_trace(&self) -> broadcast::Receiver<TraceLogEvent> {
        self.trace_tx.subscribe()
    }

    /// Subscribes to the server shutdown signal.
    #[must_use]
    pub fn subscribe_shutdown(&self) -> watch::Receiver<bool> {
        self.shutdown_rx.clone()
    }

    /// Cooperatively cancels any currently running workload job and drains queued jobs.
    pub fn cancel_active_for_shutdown(&self) {
        if let Some(stop) = lock_unpoisoned(&self.active_stop).clone() {
            stop.cancel();
        }
        let mut sched = lock_unpoisoned(&self.scheduler);
        let _ = sched.drain_waiting_jobs();
    }

    /// Non-blocking enqueue to a single viewer's discrete mailbox.
    pub fn send_direct(&self, conn_id: ConnectionId, msg: ServerMessage) {
        let viewers = lock_unpoisoned(&self.viewers);
        if let Some(handle) = viewers.get(&conn_id)
            && let Err(mpsc::error::TrySendError::Full(_)) = handle.direct_tx.try_send(msg)
        {
            handle.mailbox_dropped.store(true, Ordering::Release);
        }
    }

    fn broadcast_direct(&self, msg: ServerMessage) {
        let viewers = lock_unpoisoned(&self.viewers);
        for handle in viewers.values() {
            if let Err(mpsc::error::TrySendError::Full(_)) = handle.direct_tx.try_send(msg.clone())
            {
                handle.mailbox_dropped.store(true, Ordering::Release);
            }
        }
    }

    fn bump_queue_gen(&self) {
        self.queue_gen_tx.send_modify(|generation| {
            *generation = generation.wrapping_add(1);
        });
    }
}

/// Runs the 100 ms Always-On Runtime HUD telemetry broadcaster on `rt-control`.
pub async fn run_telemetry_loop(hub: Arc<ControlHub>) {
    let mut shutdown_rx = hub.subscribe_shutdown();
    let mut interval =
        tokio::time::interval(Duration::from_millis(hub.config.telemetry_interval_ms));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

    let mut prev_alloc = (hub.alloc_snapshot)();
    let mut prev_tick = Instant::now();

    loop {
        tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = interval.tick() => {
                let now = Instant::now();
                let elapsed_ms = now.saturating_duration_since(prev_tick).as_millis() as u64;
                let cur_alloc = (hub.alloc_snapshot)();
                let rates = cur_alloc.rates_since(prev_alloc, elapsed_ms);
                prev_alloc = cur_alloc;
                prev_tick = now;

                let connected_peers = {
                    let sched = lock_unpoisoned(&hub.scheduler);
                    sched.connected_peers()
                };

                let snapshot = TelemetrySnapshot {
                    heap_in_use_bytes: cur_alloc.heap_in_use_bytes.min(MAX_SAFE_JS_INT),
                    rss_bytes: read_process_rss_bytes().map(|b| b.min(MAX_SAFE_JS_INT)),
                    alloc_ops_per_sec: rates.alloc_ops_per_sec.min(MAX_SAFE_JS_INT),
                    dealloc_ops_per_sec: rates.dealloc_ops_per_sec.min(MAX_SAFE_JS_INT),
                    active_workload_tasks: hub.active_workload_tasks.load(Ordering::Relaxed),
                    connected_peers,
                    uptime_ms: hub.uptime_ms(),
                };

                hub.telemetry_tx.send_modify(|(generation, slot)| {
                    *generation = generation.wrapping_add(1);
                    *slot = Some(snapshot);
                });
            }
        }
    }
}

struct ActiveRunCleanup<'a> {
    hub: &'a ControlHub,
}

impl Drop for ActiveRunCleanup<'_> {
    fn drop(&mut self) {
        self.hub.active_workload_tasks.store(0, Ordering::Release);
        *lock_unpoisoned(&self.hub.active_stop) = None;
        self.hub.progress_tx.send_modify(|(_, slot)| {
            *slot = None;
        });
        self.hub.sympathy_progress_tx.send_modify(|(_, slot)| {
            *slot = None;
        });
    }
}

/// Coordinates single-active-job execution on `rt-workload` with an independent `rt-control`
/// hard-timeout watchdog.
pub async fn run_workload_coordinator(
    hub: Arc<ControlHub>,
    mut dispatch_rx: mpsc::Receiver<QueuedJob>,
    workload_handle: tokio::runtime::Handle,
) {
    let mut shutdown_rx = hub.subscribe_shutdown();

    loop {
        let first_job = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    hub.cancel_active_for_shutdown();
                    break;
                }
                continue;
            }
            maybe_job = dispatch_rx.recv() => {
                match maybe_job {
                    Some(job) => job,
                    None => break,
                }
            }
        };

        let mut current = Some(first_job);
        while let Some(queued) = current {
            if *shutdown_rx.borrow() {
                hub.cancel_active_for_shutdown();
                let mut sched = lock_unpoisoned(&hub.scheduler);
                sched.rollback_active_job(queued.job_id);
                break;
            }

            execute_single_job(&hub, queued, &workload_handle).await;

            if *shutdown_rx.borrow() {
                let mut sched = lock_unpoisoned(&hub.scheduler);
                let _ = sched.drain_waiting_jobs();
                sched.rollback_active_job(queued.job_id);
                drop(sched);
                hub.bump_queue_gen();
                break;
            }

            let next = {
                let mut sched = lock_unpoisoned(&hub.scheduler);
                sched.complete_active_job(queued.job_id)
            };
            hub.bump_queue_gen();
            if let Some(next_job) = next {
                tracing::info!(
                    job_id = next_job.job_id,
                    job = ?next_job.job,
                    "promoted next queued workload job to active slot"
                );
            }
            current = next;
        }
    }
}

async fn execute_single_job(
    hub: &Arc<ControlHub>,
    queued: QueuedJob,
    workload_handle: &tokio::runtime::Handle,
) {
    let runner_cfg = hub.config.runner;
    let effective_threads = match queued.job {
        WorkloadJob::Load(load_job) => usize::from(load_job.concurrency())
            .min(runner_cfg.max_worker_threads)
            .min(u32::MAX as usize) as u32,
        WorkloadJob::Sympathy(sympathy_job) => {
            let max_sympathy = runner_cfg.max_worker_threads.clamp(
                usize::from(SYMPATHY_MIN_THREADS),
                SYMPATHY_MAX_WORKER_THREADS,
            );
            usize::from(sympathy_job.requested_threads())
                .min(max_sympathy)
                .min(u32::MAX as usize) as u32
        }
    };

    let stop = Arc::new(StopSignal::new());
    *lock_unpoisoned(&hub.active_stop) = Some(Arc::clone(&stop));
    if *hub.shutdown_rx.borrow() {
        stop.cancel();
    }
    hub.active_workload_tasks
        .store(effective_threads, Ordering::Release);
    let _cleanup = ActiveRunCleanup { hub };

    // Spawn independent rt-control watchdog for cooperative hard-timeout / shutdown signaling.
    let done_notify = Arc::new(Notify::new());
    let watchdog_stop = Arc::clone(&stop);
    let watchdog_done = Arc::clone(&done_notify);
    let mut watchdog_shutdown = hub.subscribe_shutdown();
    let timeout_dur = Duration::from_millis(u64::from(runner_cfg.hard_timeout_ms));

    let watchdog_handle = tokio::spawn(async move {
        if *watchdog_shutdown.borrow() {
            watchdog_stop.cancel();
            return;
        }
        tokio::select! {
            biased;
            _ = watchdog_done.notified() => {}
            _ = watchdog_shutdown.changed() => {
                if *watchdog_shutdown.borrow() {
                    watchdog_stop.cancel();
                }
            }
            _ = tokio::time::sleep(timeout_dur) => {
                watchdog_stop.trigger_timeout();
            }
        }
    });

    match queued.job {
        WorkloadJob::Load(load_job) => {
            let arena = Arc::clone(&hub.arena);
            let alloc_fn = Arc::clone(&hub.alloc_snapshot);
            let progress_tx = hub.progress_tx.clone();
            let job_stop = Arc::clone(&stop);

            let run_result = workload_handle
                .spawn_blocking(move || {
                    arena.run_job(
                        queued.job_id,
                        load_job,
                        &runner_cfg,
                        &job_stop,
                        move || (alloc_fn)(),
                        move |tick| {
                            progress_tx.send_modify(|(generation, slot)| {
                                *generation = generation.wrapping_add(1);
                                *slot = Some(tick);
                            });
                        },
                    )
                })
                .await;

            done_notify.notify_one();
            let _ = watchdog_handle.await;

            // Clear progress watch slot BEFORE broadcasting LoadCompleted so no stale
            // LoadProgress tick can race after completion in run_ws_writer.
            hub.progress_tx.send_modify(|(_, slot)| {
                *slot = None;
            });

            match run_result {
                Ok(Ok(summary)) => {
                    tracing::info!(
                        job_id = summary.job_id,
                        total_ops = summary.total_ops,
                        elapsed_ms = summary.elapsed_ms,
                        reason = ?summary.terminated_reason,
                        "load job finished"
                    );
                    hub.broadcast_direct(ServerMessage::LoadCompleted(summary));
                }
                Ok(Err(err)) => {
                    tracing::error!(job_id = queued.job_id, error = %err, "load job execution failed");
                }
                Err(_) => {
                    tracing::error!(job_id = queued.job_id, "workload task aborted unexpectedly");
                }
            }
        }
        WorkloadJob::Sympathy(sympathy_job) => {
            let sympathy_cfg = SympathyRunnerConfig {
                max_worker_threads: runner_cfg.max_worker_threads.clamp(
                    usize::from(SYMPATHY_MIN_THREADS),
                    SYMPATHY_MAX_WORKER_THREADS,
                ),
                // Preserve 10% headroom inside the outer hard watchdog (2_250 ms at 5_000 ms).
                per_half_timeout_ms: (runner_cfg.hard_timeout_ms.saturating_mul(9) / 20)
                    .clamp(MIN_PER_HALF_TIMEOUT_MS, SYMPATHY_HALF_TIMEOUT_MS),
                progress_interval_ms: runner_cfg
                    .progress_interval_ms
                    .clamp(MIN_PROGRESS_INTERVAL_MS, SYMPATHY_PROGRESS_INTERVAL_MS),
            };
            let sympathy_arena = Arc::clone(&hub.sympathy_arena);
            let alloc_fn = Arc::clone(&hub.alloc_snapshot);
            let progress_tx = hub.sympathy_progress_tx.clone();
            let job_stop = Arc::clone(&stop);

            let run_result = workload_handle
                .spawn_blocking(move || {
                    sympathy_arena.run_job(
                        queued.job_id,
                        sympathy_job,
                        &sympathy_cfg,
                        &job_stop,
                        move || (alloc_fn)(),
                        move |tick| {
                            progress_tx.send_modify(|(generation, slot)| {
                                *generation = generation.wrapping_add(1);
                                *slot = Some(tick);
                            });
                        },
                    )
                })
                .await;

            done_notify.notify_one();
            let _ = watchdog_handle.await;

            // Clear Sympathy progress watch slot BEFORE broadcasting SympathyCompleted so no
            // stale SympathyProgress tick can overtake completion in run_ws_writer.
            hub.sympathy_progress_tx.send_modify(|(_, slot)| {
                *slot = None;
            });

            match run_result {
                Ok(Ok(summary)) => {
                    tracing::info!(
                        job_id = summary.job_id,
                        mode = ?summary.mode,
                        speedup_x100 = summary.speedup_x100,
                        elapsed_ms = summary.elapsed_ms,
                        reason = ?summary.terminated_reason,
                        "sympathy job finished"
                    );
                    hub.broadcast_direct(ServerMessage::SympathyCompleted(summary));
                }
                Ok(Err(err)) => {
                    tracing::error!(job_id = queued.job_id, error = %err, "sympathy job execution failed");
                }
                Err(_) => {
                    tracing::error!(
                        job_id = queued.job_id,
                        "sympathy workload task aborted unexpectedly"
                    );
                }
            }
        }
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
