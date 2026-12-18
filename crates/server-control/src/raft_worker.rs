//! Dedicated serialized Raft Consensus worker lane (`rt-workload`) and bounded per-IP rate limiter.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use lab_consensus::{ConsensusError, RaftCluster, run_deterministic_replay};
use protocol_schema::{
    ErrorCode, ProtocolErrorFrame, RejectionCode, ServerMessage, ValidatedRaftAction,
    ValidatedRaftReplay, ValidatedRaftReset,
};
use tokio::sync::{mpsc, watch};
use tokio::time::MissedTickBehavior;

use crate::hub::ControlHub;
use crate::scheduler::ConnectionId;
use crate::{
    MAX_RATE_LIMIT_ENTRIES, RAFT_ACTION_RATE_LIMIT_MS, RAFT_BROADCAST_INTERVAL_MS,
    RAFT_REPLAY_RATE_LIMIT_MS, RAFT_RESET_RATE_LIMIT_MS,
};

/// Validated Raft Chaos command dispatched onto the dedicated consensus worker lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaftCommand {
    Action(ValidatedRaftAction),
    Reset(ValidatedRaftReset),
    Replay(ValidatedRaftReplay),
}

/// Cooldown bucket applied per canonical client IP for Raft commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaftLimitKind {
    Action,
    Reset,
    Replay,
}

impl RaftCommand {
    /// Returns the per-IP rate-limit bucket governing this command.
    #[must_use]
    pub const fn limit_kind(&self) -> RaftLimitKind {
        match self {
            Self::Action(_) => RaftLimitKind::Action,
            Self::Reset(_) => RaftLimitKind::Reset,
            Self::Replay(_) => RaftLimitKind::Replay,
        }
    }
}

/// Dispatched Raft work item bound to a specific viewer connection.
#[derive(Debug, Clone)]
pub struct RaftWorkItem {
    pub conn_id: ConnectionId,
    pub cmd: RaftCommand,
}

#[derive(Debug, Clone, Copy, Default)]
struct IpRaftTimestamps {
    last_action_ms: Option<u64>,
    last_reset_ms: Option<u64>,
    last_replay_ms: Option<u64>,
}

impl IpRaftTimestamps {
    fn latest_activity_ms(&self) -> u64 {
        self.last_action_ms
            .unwrap_or(0)
            .max(self.last_reset_ms.unwrap_or(0))
            .max(self.last_replay_ms.unwrap_or(0))
    }

    fn is_expired(&self, now_ms: u64) -> bool {
        let action_exp = self
            .last_action_ms
            .is_none_or(|ts| now_ms.saturating_sub(ts) >= RAFT_ACTION_RATE_LIMIT_MS);
        let reset_exp = self
            .last_reset_ms
            .is_none_or(|ts| now_ms.saturating_sub(ts) >= RAFT_RESET_RATE_LIMIT_MS);
        let replay_exp = self
            .last_replay_ms
            .is_none_or(|ts| now_ms.saturating_sub(ts) >= RAFT_REPLAY_RATE_LIMIT_MS);
        action_exp && reset_exp && replay_exp
    }
}

/// Unified bounded-memory per-IP cooldown tracker (`<= 4,096` entries across action/reset/replay).
#[derive(Debug, Default)]
pub struct RaftRateLimiter {
    entries: HashMap<IpAddr, IpRaftTimestamps>,
}

impl RaftRateLimiter {
    /// Returns current tracked IP entry count (always `<= MAX_RATE_LIMIT_ENTRIES`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no IP timestamps are tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Checks whether `ip` is permitted without mutating state (so `QueueFull` never charges cooldown).
    pub fn check(&self, ip: IpAddr, now_ms: u64, kind: RaftLimitKind) -> Result<(), u32> {
        let Some(rec) = self.entries.get(&ip) else {
            return Ok(());
        };
        let (last_opt, window_ms) = match kind {
            RaftLimitKind::Action => (rec.last_action_ms, RAFT_ACTION_RATE_LIMIT_MS),
            RaftLimitKind::Reset => (rec.last_reset_ms, RAFT_RESET_RATE_LIMIT_MS),
            RaftLimitKind::Replay => (rec.last_replay_ms, RAFT_REPLAY_RATE_LIMIT_MS),
        };
        if let Some(last_ms) = last_opt {
            let elapsed = now_ms.saturating_sub(last_ms);
            if elapsed < window_ms {
                let remaining = window_ms.saturating_sub(elapsed).max(1);
                return Err(u32::try_from(remaining).unwrap_or(u32::MAX));
            }
        }
        Ok(())
    }

    /// Records an accepted Raft command timestamp for `ip`, enforcing `<= MAX_RATE_LIMIT_ENTRIES`.
    pub fn record(&mut self, ip: IpAddr, now_ms: u64, kind: RaftLimitKind) {
        if self.entries.len() >= MAX_RATE_LIMIT_ENTRIES && !self.entries.contains_key(&ip) {
            self.entries.retain(|_, rec| !rec.is_expired(now_ms));
            if self.entries.len() >= MAX_RATE_LIMIT_ENTRIES
                && let Some(oldest_ip) = self
                    .entries
                    .iter()
                    .min_by_key(|(_, rec)| rec.latest_activity_ms())
                    .map(|(&addr, _)| addr)
            {
                self.entries.remove(&oldest_ip);
            }
        }

        let rec = self.entries.entry(ip).or_default();
        match kind {
            RaftLimitKind::Action => rec.last_action_ms = Some(now_ms),
            RaftLimitKind::Reset => rec.last_reset_ms = Some(now_ms),
            RaftLimitKind::Replay => rec.last_replay_ms = Some(now_ms),
        }
    }
}

/// Runs the dedicated serialized Raft Consensus worker asynchronously on `rt-workload`.
///
/// - Zero extra blocking OS threads (pure microsecond in-memory state transitions).
/// - Completely pauses periodic ticking when `0` `/lab` WebSocket clients are connected (`0%` idle CPU).
/// - Broadcasts live `10 Hz` snapshots whenever `>= 1` viewer is connected.
/// - Executes isolated deterministic seed replays privately without mutating the shared live cluster.
pub async fn run_raft_worker(
    hub: Arc<ControlHub>,
    mut cluster: RaftCluster,
    mut raft_rx: mpsc::Receiver<RaftWorkItem>,
    mut viewers_active_rx: watch::Receiver<bool>,
) {
    let mut shutdown_rx = hub.subscribe_shutdown();

    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        let active = *viewers_active_rx.borrow_and_update();
        if !active {
            // Idle mode: zero interval timer, 0% background CPU until a viewer connects.
            tokio::select! {
                biased;
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                res = viewers_active_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
                maybe_item = raft_rx.recv() => {
                    let Some(item) = maybe_item else {
                        break;
                    };
                    execute_raft_item(&hub, &mut cluster, item);
                }
            }
            continue;
        }

        // Active spectator mode: tick cluster 1 virtual step (10 ms) every 100 ms real-time (10 Hz).
        let mut ticker = tokio::time::interval(Duration::from_millis(RAFT_BROADCAST_INTERVAL_MS));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        // Consume immediate tick so first step advances 100 ms after viewer joins.
        ticker.tick().await;

        while *viewers_active_rx.borrow_and_update() {
            tokio::select! {
                biased;
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        return;
                    }
                }
                res = viewers_active_rx.changed() => {
                    if res.is_err() {
                        return;
                    }
                    if !*viewers_active_rx.borrow_and_update() {
                        break;
                    }
                }
                _ = ticker.tick() => {
                    cluster.step_tick();
                    hub.publish_raft_snapshot(cluster.snapshot());
                }
                maybe_item = raft_rx.recv() => {
                    let Some(item) = maybe_item else {
                        return;
                    };
                    execute_raft_item(&hub, &mut cluster, item);
                }
            }
        }
    }
}

fn execute_raft_item(hub: &ControlHub, cluster: &mut RaftCluster, item: RaftWorkItem) {
    let conn_id = item.conn_id;
    match item.cmd {
        RaftCommand::Action(action) => match cluster.apply_action(&action) {
            Ok(ack) => {
                tracing::info!(
                    action = %ack.action_label,
                    at_ms = ack.at_ms,
                    term = ack.term,
                    "raft chaos action applied"
                );
                hub.publish_raft_snapshot(cluster.snapshot());
                hub.send_direct(conn_id, ServerMessage::RaftActionResult(ack));
            }
            Err(err) => send_consensus_error(hub, conn_id, err),
        },
        RaftCommand::Reset(req) => {
            let ack = cluster.reset(req.seed());
            tracing::info!(seed = req.seed(), "shared raft cluster reset with seed");
            hub.publish_raft_snapshot(cluster.snapshot());
            hub.send_direct(conn_id, ServerMessage::RaftActionResult(ack));
        }
        RaftCommand::Replay(req) => {
            let outcome = run_deterministic_replay(&req);
            tracing::info!(
                seed = outcome.seed,
                preset = ?outcome.preset,
                horizon_ms = outcome.horizon_ms,
                digest = %outcome.state_digest_hex,
                rollbacks = outcome.rollbacks_count,
                elapsed_us = outcome.elapsed_us,
                safety_verified = outcome.safety_verified,
                "isolated deterministic raft replay completed"
            );
            hub.send_direct(conn_id, ServerMessage::RaftReplayResult(outcome));
        }
    }
}

fn send_consensus_error(hub: &ControlHub, conn_id: ConnectionId, err: ConsensusError) {
    match err {
        ConsensusError::NoLeader => {
            hub.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::RaftNoLeader,
                    retry_after_ms: None,
                },
            );
        }
        ConsensusError::LogFull { .. } => {
            hub.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::RaftLogFull,
                    retry_after_ms: None,
                },
            );
        }
        ConsensusError::InvalidNode { .. } | ConsensusError::InvalidSchedule { .. } => {
            hub.send_direct(
                conn_id,
                ServerMessage::ServerError(ProtocolErrorFrame {
                    code: ErrorCode::OutOfBounds,
                    detail: "invalid Raft consensus parameters".to_owned(),
                }),
            );
        }
    }
}
