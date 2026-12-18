//! Dedicated serialized WAL I/O worker lane (`rt-workload`) and unified bounded per-IP WAL rate limiter.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

use lab_storage::{StorageError, WalEngine};
use protocol_schema::{
    ErrorCode, ProtocolErrorFrame, RejectionCode, ServerMessage, ValidatedWalAppend,
    ValidatedWalFaultSim, ValidatedWalInspectFrame, ValidatedWalLookup,
};
use tokio::sync::mpsc;

use crate::hub::ControlHub;
use crate::scheduler::ConnectionId;
use crate::{MAX_RATE_LIMIT_ENTRIES, WAL_READ_RATE_LIMIT_MS, WAL_WRITE_RATE_LIMIT_MS};

/// Validated Binary WAL operation dispatched onto the dedicated serialized WAL worker lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalCommand {
    Append(ValidatedWalAppend),
    Lookup(ValidatedWalLookup),
    InspectFrame(ValidatedWalInspectFrame),
    SimulateFault(ValidatedWalFaultSim),
}

impl WalCommand {
    /// Returns `true` if this operation writes to disk (`1,000 ms` write cooldown vs. `250 ms` read).
    #[must_use]
    pub const fn is_write(&self) -> bool {
        matches!(self, Self::Append(_))
    }
}

/// Dispatched WAL work item bound to a specific viewer connection.
#[derive(Debug, Clone)]
pub struct WalWorkItem {
    pub conn_id: ConnectionId,
    pub cmd: WalCommand,
}

#[derive(Debug, Clone, Copy, Default)]
struct IpWalTimestamps {
    last_write_ms: Option<u64>,
    last_read_ms: Option<u64>,
}

impl IpWalTimestamps {
    fn latest_activity_ms(&self) -> u64 {
        self.last_write_ms
            .unwrap_or(0)
            .max(self.last_read_ms.unwrap_or(0))
    }

    fn is_expired(&self, now_ms: u64) -> bool {
        let write_expired = self
            .last_write_ms
            .is_none_or(|ts| now_ms.saturating_sub(ts) >= WAL_WRITE_RATE_LIMIT_MS);
        let read_expired = self
            .last_read_ms
            .is_none_or(|ts| now_ms.saturating_sub(ts) >= WAL_READ_RATE_LIMIT_MS);
        write_expired && read_expired
    }
}

/// Unified bounded-memory per-IP cooldown tracker (`<= 4,096` total entries across reads & writes).
#[derive(Debug, Default)]
pub struct WalRateLimiter {
    entries: HashMap<IpAddr, IpWalTimestamps>,
}

impl WalRateLimiter {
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
    pub fn check(&self, ip: IpAddr, now_ms: u64, is_write: bool) -> Result<(), u32> {
        let Some(rec) = self.entries.get(&ip) else {
            return Ok(());
        };
        let (last_opt, window_ms) = if is_write {
            (rec.last_write_ms, WAL_WRITE_RATE_LIMIT_MS)
        } else {
            (rec.last_read_ms, WAL_READ_RATE_LIMIT_MS)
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

    /// Records a committed/accepted WAL command timestamp for `ip`, enforcing `<= MAX_RATE_LIMIT_ENTRIES`.
    pub fn record(&mut self, ip: IpAddr, now_ms: u64, is_write: bool) {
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
        if is_write {
            rec.last_write_ms = Some(now_ms);
        } else {
            rec.last_read_ms = Some(now_ms);
        }
    }
}

/// Runs the dedicated serialized WAL I/O worker loop on `rt-workload`.
///
/// Drains the single bounded `wal_rx` (`cap = 32`, zero double-buffering) one item at a time
/// onto `workload_handle.spawn_blocking(...)` so disk `sync_data()` never blocks `rt-control`,
/// never stalls behind the 5-second CPU benchmark queue, and exits immediately on shutdown
/// without draining queued items.
pub async fn run_wal_worker(
    hub: Arc<ControlHub>,
    engine: WalEngine,
    mut wal_rx: mpsc::Receiver<WalWorkItem>,
    workload_handle: tokio::runtime::Handle,
) {
    let mut shutdown_rx = hub.subscribe_shutdown();
    let mut engine_opt = Some(engine);

    loop {
        let item = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            maybe_item = wal_rx.recv() => {
                let Some(item) = maybe_item else {
                    break;
                };
                item
            }
        };

        if *shutdown_rx.borrow() {
            break;
        }

        let Some(mut eng) = engine_opt.take() else {
            break;
        };
        let worker_hub = Arc::clone(&hub);
        match workload_handle
            .spawn_blocking(move || {
                execute_wal_item(&worker_hub, &mut eng, item);
                eng
            })
            .await
        {
            Ok(returned_eng) => {
                engine_opt = Some(returned_eng);
            }
            Err(_) => {
                tracing::error!("binary WAL blocking task terminated unexpectedly");
                break;
            }
        }
    }
}

fn execute_wal_item(hub: &ControlHub, engine: &mut WalEngine, item: WalWorkItem) {
    let conn_id = item.conn_id;
    match item.cmd {
        WalCommand::Append(req) => {
            let now_ms = ControlHub::now_unix_ms();
            match engine.append(&req, now_ms) {
                Ok(outcome) => {
                    let snap = engine.snapshot();
                    tracing::info!(
                        seq = outcome.frame.summary.seq,
                        segment_id = outcome.frame.summary.segment_id,
                        offset = outcome.frame.summary.offset,
                        write_us = outcome.write_us,
                        fsync_us = outcome.fsync_us,
                        rotated = outcome.rotated,
                        "binary WAL frame appended & synced"
                    );
                    hub.publish_wal_snapshot(snap);
                    hub.send_direct(conn_id, ServerMessage::WalAppendResult(outcome));
                }
                Err(err) => {
                    tracing::error!(error = %err, "binary WAL append failed");
                    send_storage_error(hub, conn_id, err);
                }
            }
        }
        WalCommand::Lookup(req) => match engine.lookup(&req) {
            Ok(outcome) => {
                tracing::info!(
                    status = ?outcome.status,
                    disk_reads = outcome.disk_reads,
                    elapsed_us = outcome.elapsed_us,
                    "binary WAL lookup completed"
                );
                hub.send_direct(conn_id, ServerMessage::WalLookupResult(outcome));
            }
            Err(err) => {
                tracing::error!(error = %err, "binary WAL lookup failed");
                send_storage_error(hub, conn_id, err);
            }
        },
        WalCommand::InspectFrame(req) => match engine.inspect_frame(req.seq()) {
            Ok(detail) => {
                hub.send_direct(conn_id, ServerMessage::WalFrameInspection(detail));
            }
            Err(err) => send_storage_error(hub, conn_id, err),
        },
        WalCommand::SimulateFault(req) => match engine.simulate_fault(&req) {
            Ok(sim) => {
                tracing::info!(
                    fault = ?sim.fault,
                    target_seq = sim.target_seq,
                    mutated_offset = sim.mutated_offset,
                    recovered = sim.valid_frames_recovered,
                    truncated_bytes = sim.truncated_bytes,
                    "isolated binary WAL fault replay completed"
                );
                hub.send_direct(conn_id, ServerMessage::WalFaultResult(sim));
            }
            Err(err) => send_storage_error(hub, conn_id, err),
        },
    }
}

fn send_storage_error(hub: &ControlHub, conn_id: ConnectionId, err: StorageError) {
    match err {
        StorageError::NotFound { .. } => {
            hub.send_direct(
                conn_id,
                ServerMessage::JobRejected {
                    code: RejectionCode::WalNotFound,
                    retry_after_ms: None,
                },
            );
        }
        StorageError::InvalidInput { .. } => {
            hub.send_direct(
                conn_id,
                ServerMessage::ServerError(ProtocolErrorFrame {
                    code: ErrorCode::OutOfBounds,
                    detail: "invalid WAL request parameters".to_owned(),
                }),
            );
        }
        StorageError::InvalidConfig { .. }
        | StorageError::SegmentCorrupt { .. }
        | StorageError::Io { .. } => {
            hub.send_direct(
                conn_id,
                ServerMessage::ServerError(ProtocolErrorFrame {
                    code: ErrorCode::InternalEncodingError,
                    detail: "binary WAL storage engine I/O error".to_owned(),
                }),
            );
        }
    }
}
