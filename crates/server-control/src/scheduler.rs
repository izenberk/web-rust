//! Pure synchronous multiplayer scheduler, connection capper, and bounded per-IP rate limiter.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;

use protocol_schema::{
    LoadBenchmarkMode, MAX_SAFE_JS_INT, QueueStatusSnapshot, RejectionCode, SympathyExperimentMode,
    ValidatedLoadJob, ValidatedSympathyJob,
};

use crate::{
    MAX_CONCURRENT_VIEWERS, MAX_CONNECTIONS_PER_IP, MAX_QUEUE_DEPTH, MAX_RATE_LIMIT_ENTRIES,
};

/// Monotonic identifier assigned to each accepted WebSocket viewer connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionId(pub u64);

/// Reason a new WebSocket connection was rejected prior to upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionRejectReason {
    /// Global viewer ceiling reached (`HTTP 503`).
    ServerFull,
    /// Per-IP concurrent connection cap reached (`HTTP 429`).
    PerIpLimitReached,
}

/// Discriminated workload job arbitrated by the shared single-active-job FIFO scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadJob {
    Load(ValidatedLoadJob),
    Sympathy(ValidatedSympathyJob),
}

impl WorkloadJob {
    /// Load Arena benchmark mode, if this is a Load Arena job.
    #[must_use]
    pub const fn load_mode(&self) -> Option<LoadBenchmarkMode> {
        match self {
            Self::Load(job) => Some(job.mode()),
            Self::Sympathy(_) => None,
        }
    }

    /// Mechanical Sympathy Lab experiment mode, if this is a Sympathy Lab job.
    #[must_use]
    pub const fn sympathy_mode(&self) -> Option<SympathyExperimentMode> {
        match self {
            Self::Load(_) => None,
            Self::Sympathy(job) => Some(job.mode()),
        }
    }
}

/// Active or waiting workload job owned by a specific connection and client IP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueuedJob {
    pub job_id: u64,
    pub owner_conn: ConnectionId,
    pub owner_ip: IpAddr,
    pub job: WorkloadJob,
}

/// Deterministic outcome of [`Scheduler::submit_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// Server was idle; job immediately claimed the active execution slot (`queue_position = 0`).
    StartedImmediately { job: QueuedJob },
    /// Active slot was occupied; job was appended FIFO at `queue_position` (`1..=max_queue_depth`).
    Queued { job_id: u64, queue_position: u16 },
    /// Submission rejected fail-closed without mutating existing queued jobs.
    Rejected {
        code: RejectionCode,
        retry_after_ms: Option<u32>,
    },
}

/// Deterministic outcome of [`Scheduler::cancel_queued_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// Pending queued job was removed before reaching the active slot.
    Cancelled { job_id: u64 },
    /// Job was already active, unknown, or owned by a different IP.
    Rejected { code: RejectionCode },
}

/// Synchronous state machine enforcing global/per-IP connection caps, single active job,
/// bounded FIFO queue, per-IP fairness, and bounded-memory rate limiting.
#[derive(Debug)]
pub struct Scheduler {
    max_viewers: usize,
    max_conns_per_ip: usize,
    max_queue_depth: usize,
    rate_limit_ms: u64,
    next_conn_id: u64,
    next_job_id: u64,
    connections: HashMap<ConnectionId, IpAddr>,
    conns_per_ip: HashMap<IpAddr, usize>,
    active: Option<QueuedJob>,
    waiting: VecDeque<QueuedJob>,
    rate_limits: HashMap<IpAddr, u64>,
}

impl Scheduler {
    /// Creates a new bounded scheduler with explicit operational limits.
    ///
    /// Limits are clamped to compile-time ceilings so misuse cannot allocate unbounded memory.
    #[must_use]
    pub fn new(
        max_viewers: usize,
        max_conns_per_ip: usize,
        max_queue_depth: usize,
        rate_limit_ms: u64,
    ) -> Self {
        let clamped_viewers = max_viewers.clamp(1, MAX_CONCURRENT_VIEWERS);
        let clamped_per_ip = max_conns_per_ip.clamp(1, MAX_CONNECTIONS_PER_IP);
        let clamped_queue = max_queue_depth.clamp(1, MAX_QUEUE_DEPTH);

        Self {
            max_viewers: clamped_viewers,
            max_conns_per_ip: clamped_per_ip,
            max_queue_depth: clamped_queue,
            rate_limit_ms,
            next_conn_id: 1,
            next_job_id: 1,
            connections: HashMap::with_capacity(clamped_viewers.min(64)),
            conns_per_ip: HashMap::with_capacity(clamped_viewers.min(64)),
            active: None,
            waiting: VecDeque::with_capacity(clamped_queue),
            rate_limits: HashMap::new(),
        }
    }

    /// Registers a new viewer connection prior to WebSocket upgrade.
    pub fn register_connection(
        &mut self,
        ip: IpAddr,
    ) -> Result<ConnectionId, ConnectionRejectReason> {
        let canonical = ip.to_canonical();
        if self.connections.len() >= self.max_viewers {
            return Err(ConnectionRejectReason::ServerFull);
        }

        let current_ip_conns = self.conns_per_ip.get(&canonical).copied().unwrap_or(0);
        if current_ip_conns >= self.max_conns_per_ip {
            return Err(ConnectionRejectReason::PerIpLimitReached);
        }

        let conn_id = ConnectionId(self.next_conn_id);
        self.next_conn_id = self.next_conn_id.saturating_add(1);
        self.connections.insert(conn_id, canonical);
        self.conns_per_ip.insert(canonical, current_ip_conns + 1);
        Ok(conn_id)
    }

    /// Unregisters a disconnecting viewer connection.
    ///
    /// If the disconnecting connection owned a **waiting** job in the queue, cancels and
    /// removes it and returns `Some(job_id)`. If it owned the **active** running job, the
    /// active run continues uninterrupted for remaining spectators (`None`).
    pub fn unregister_connection(&mut self, conn_id: ConnectionId) -> Option<u64> {
        if let Some(ip) = self.connections.remove(&conn_id)
            && let Some(count) = self.conns_per_ip.get_mut(&ip)
        {
            if *count <= 1 {
                self.conns_per_ip.remove(&ip);
            } else {
                *count -= 1;
            }
        }

        if let Some(idx) = self.waiting.iter().position(|j| j.owner_conn == conn_id) {
            return self.waiting.remove(idx).map(|removed| removed.job_id);
        }

        None
    }

    /// Attempts to start or enqueue a validated Load Arena job for `(conn_id, ip)` at `now_ms`.
    pub fn submit_job(
        &mut self,
        conn_id: ConnectionId,
        ip: IpAddr,
        job: ValidatedLoadJob,
        now_ms: u64,
    ) -> SubmitOutcome {
        self.submit_workload_job(conn_id, ip, WorkloadJob::Load(job), now_ms)
    }

    /// Attempts to start or enqueue any validated workload job (Load Arena or Sympathy Lab)
    /// inside the single shared global FIFO queue for `(conn_id, ip)` at `now_ms`.
    pub fn submit_workload_job(
        &mut self,
        conn_id: ConnectionId,
        ip: IpAddr,
        job: WorkloadJob,
        now_ms: u64,
    ) -> SubmitOutcome {
        let canonical = ip.to_canonical();
        if self.connections.get(&conn_id) != Some(&canonical) {
            return SubmitOutcome::Rejected {
                code: RejectionCode::InvalidRequest,
                retry_after_ms: None,
            };
        }

        // 1. Per-IP queue fairness: at most 1 active or queued job per IP.
        let has_active = self.active.is_some_and(|a| a.owner_ip == canonical);
        let has_queued = self.waiting.iter().any(|q| q.owner_ip == canonical);
        if has_active || has_queued {
            return SubmitOutcome::Rejected {
                code: RejectionCode::ClientAlreadyQueued,
                retry_after_ms: None,
            };
        }

        // 2. Per-IP submission rate limit (1 job per rate_limit_ms).
        if let Some(&last_ms) = self.rate_limits.get(&canonical) {
            let elapsed = now_ms.saturating_sub(last_ms);
            if elapsed < self.rate_limit_ms {
                let remaining = (self.rate_limit_ms - elapsed)
                    .min(u64::from(u32::MAX))
                    .max(1) as u32;
                return SubmitOutcome::Rejected {
                    code: RejectionCode::RateLimited,
                    retry_after_ms: Some(remaining),
                };
            }
        }

        // 3. Global waiting queue cap (never evict existing queued jobs; does not consume rate limit).
        if self.active.is_some() && self.waiting.len() >= self.max_queue_depth {
            return SubmitOutcome::Rejected {
                code: RejectionCode::QueueFull,
                retry_after_ms: None,
            };
        }

        // 4. Allocate JS-safe monotonic job_id.
        if self.next_job_id > MAX_SAFE_JS_INT {
            return SubmitOutcome::Rejected {
                code: RejectionCode::ServerBusy,
                retry_after_ms: None,
            };
        }
        let job_id = self.next_job_id;
        self.next_job_id = self.next_job_id.saturating_add(1);

        // 5. Record bounded rate-limit timestamp.
        self.record_rate_limit(canonical, now_ms);

        let entry = QueuedJob {
            job_id,
            owner_conn: conn_id,
            owner_ip: canonical,
            job,
        };

        if self.active.is_none() {
            self.active = Some(entry);
            SubmitOutcome::StartedImmediately { job: entry }
        } else {
            self.waiting.push_back(entry);
            let queue_position = self.waiting.len().min(usize::from(u16::MAX)) as u16;
            SubmitOutcome::Queued {
                job_id,
                queue_position,
            }
        }
    }

    /// Cancels a pending queued job if it is still waiting and owned by `ip`.
    pub fn cancel_queued_job(&mut self, ip: IpAddr, job_id: u64) -> CancelOutcome {
        let canonical = ip.to_canonical();
        if let Some(idx) = self
            .waiting
            .iter()
            .position(|j| j.job_id == job_id && j.owner_ip == canonical)
            && let Some(removed) = self.waiting.remove(idx)
        {
            return CancelOutcome::Cancelled {
                job_id: removed.job_id,
            };
        }

        CancelOutcome::Rejected {
            code: RejectionCode::JobNotCancellable,
        }
    }

    /// Marks the active job completed and promotes the next FIFO waiting job (if any).
    pub fn complete_active_job(&mut self, job_id: u64) -> Option<QueuedJob> {
        if !self.active.is_some_and(|a| a.job_id == job_id) {
            return None;
        }
        self.active = self.waiting.pop_front();
        self.active
    }

    /// Rolls back an active job if workload dispatch fails (e.g., during server shutdown).
    pub fn rollback_active_job(&mut self, job_id: u64) {
        if self.active.is_some_and(|a| a.job_id == job_id) {
            self.active = None;
        }
    }

    /// Clears all pending queued jobs during graceful server shutdown.
    pub fn drain_waiting_jobs(&mut self) -> usize {
        let count = self.waiting.len();
        self.waiting.clear();
        count
    }

    /// Builds a wire-valid [`QueueStatusSnapshot`] personalized for `ip`.
    #[must_use]
    pub fn queue_status_for(&self, ip: IpAddr) -> QueueStatusSnapshot {
        let canonical = ip.to_canonical();
        let active_job_id = self.active.map(|a| a.job_id);
        let active_mode = self.active.and_then(|a| a.job.load_mode());
        let active_sympathy_mode = self.active.and_then(|a| a.job.sympathy_mode());
        let queued_count = self.waiting.len().min(usize::from(u16::MAX)) as u16;
        let max_queue_depth = self.max_queue_depth.min(usize::from(u16::MAX)) as u16;
        let spectator_count = self.connections.len().min(u32::MAX as usize) as u32;

        let (your_job_id, your_position) = if let Some(active) = self.active
            && active.owner_ip == canonical
        {
            (Some(active.job_id), Some(0))
        } else if let Some((idx, queued)) = self
            .waiting
            .iter()
            .enumerate()
            .find(|(_, q)| q.owner_ip == canonical)
        {
            (
                Some(queued.job_id),
                Some((idx + 1).min(usize::from(u16::MAX)) as u16),
            )
        } else {
            (None, None)
        };

        QueueStatusSnapshot {
            active_job_id,
            active_mode,
            active_sympathy_mode,
            queued_count,
            max_queue_depth,
            spectator_count,
            your_job_id,
            your_position,
        }
    }

    /// Current total connected viewers.
    #[must_use]
    pub fn connected_peers(&self) -> u32 {
        self.connections.len().min(u32::MAX as usize) as u32
    }

    /// Current active job, if any.
    #[must_use]
    pub const fn active_job(&self) -> Option<QueuedJob> {
        self.active
    }

    /// Current waiting queue length.
    #[must_use]
    pub fn waiting_len(&self) -> usize {
        self.waiting.len()
    }

    /// Current number of entries in the bounded per-IP rate-limit table.
    #[must_use]
    pub fn rate_limit_entry_count(&self) -> usize {
        self.rate_limits.len()
    }

    fn record_rate_limit(&mut self, ip: IpAddr, now_ms: u64) {
        if !self.rate_limits.contains_key(&ip) && self.rate_limits.len() >= MAX_RATE_LIMIT_ENTRIES {
            // First purge all expired cooldown entries.
            self.rate_limits
                .retain(|_, &mut ts| now_ms.saturating_sub(ts) < self.rate_limit_ms);

            // If still at cap under a massive rotating-IP burst, evict the oldest timestamp.
            if self.rate_limits.len() >= MAX_RATE_LIMIT_ENTRIES
                && let Some((&oldest_ip, _)) = self.rate_limits.iter().min_by_key(|&(_, &ts)| ts)
            {
                self.rate_limits.remove(&oldest_ip);
            }
        }
        self.rate_limits.insert(ip, now_ms);
    }
}
