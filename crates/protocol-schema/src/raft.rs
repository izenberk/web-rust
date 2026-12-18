//! Consensus & Chaos in a Box (Module 04) wire contracts and strict validation.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::constants::{
    MAX_SAFE_JS_INT, RAFT_DIGEST_HEX_LEN, RAFT_MAX_ACTION_LABEL_BYTES, RAFT_MAX_COMMAND_BYTES,
    RAFT_MAX_DELAY_MS, RAFT_MAX_DROP_RATE_PCT, RAFT_MAX_EVENT_SUMMARY_BYTES,
    RAFT_MAX_INFLIGHT_PACKETS, RAFT_MAX_LOG_ENTRIES, RAFT_MAX_REPLAY_ACTIONS,
    RAFT_MAX_REPLAY_EVENTS, RAFT_MAX_REPLAY_HORIZON_MS, RAFT_MIN_COMMAND_BYTES,
    RAFT_MIN_REPLAY_HORIZON_MS, RAFT_NODE_COUNT, RAFT_RECENT_EVENTS_CAP, RAFT_SNAPSHOT_PACKETS_CAP,
};
use crate::error::ProtocolError;
use crate::wal::validate_ascii_field;

/// Raft server role in the 5-node consensus state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RaftRole {
    Follower,
    Candidate,
    Leader,
}

/// RPC message kind travelling across the virtual in-memory Raft network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RaftRpcKind {
    RequestVote,
    RequestVoteReply,
    AppendEntries,
    AppendEntriesReply,
}

/// Observable consensus or fault-injection event recorded in live and replay traces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RaftEventKind {
    ElectionStarted,
    LeaderElected,
    ClientProposed,
    EntryCommitted,
    LogRolledBack,
    NodeKilled,
    NodeRestarted,
    Partitioned,
    Healed,
    FaultConfigChanged,
    PacketDropped,
    ClusterReset,
}

/// Named built-in chaos scenario preset for isolated deterministic replays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RaftScenarioPreset {
    LeaderFailover,
    SplitBrainRollback,
    FlakyNetwork,
    CustomSchedule,
}

/// Unvalidated interactive chaos or proposal command decoded from client JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum RaftChaosAction {
    KillLeader,
    KillNode {
        node_id: u8,
    },
    RestartNode {
        node_id: u8,
    },
    RestartAll,
    Partition3v2,
    HealNetwork,
    SetNetworkFaults {
        delay_ms: u32,
        drop_rate_pct: u8,
    },
    Propose {
        command: String,
        target_node: Option<u8>,
    },
}

/// Strict ingress mirror rejecting unknown fields on every `RaftChaosAction` variant.
///
/// Unit variants use empty struct form `{}` so `serde`'s internally-tagged enum deserializer
/// enforces `deny_unknown_fields` strictly instead of skipping extra keys.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum StrictRaftChaosAction {
    KillLeader {},
    KillNode {
        node_id: u8,
    },
    RestartNode {
        node_id: u8,
    },
    RestartAll {},
    Partition3v2 {},
    HealNetwork {},
    SetNetworkFaults {
        delay_ms: u32,
        drop_rate_pct: u8,
    },
    Propose {
        command: String,
        #[serde(default)]
        target_node: Option<u8>,
    },
}

impl From<StrictRaftChaosAction> for RaftChaosAction {
    fn from(value: StrictRaftChaosAction) -> Self {
        match value {
            StrictRaftChaosAction::KillLeader {} => Self::KillLeader,
            StrictRaftChaosAction::KillNode { node_id } => Self::KillNode { node_id },
            StrictRaftChaosAction::RestartNode { node_id } => Self::RestartNode { node_id },
            StrictRaftChaosAction::RestartAll {} => Self::RestartAll,
            StrictRaftChaosAction::Partition3v2 {} => Self::Partition3v2,
            StrictRaftChaosAction::HealNetwork {} => Self::HealNetwork,
            StrictRaftChaosAction::SetNetworkFaults {
                delay_ms,
                drop_rate_pct,
            } => Self::SetNetworkFaults {
                delay_ms,
                drop_rate_pct,
            },
            StrictRaftChaosAction::Propose {
                command,
                target_node,
            } => Self::Propose {
                command,
                target_node,
            },
        }
    }
}

/// Unvalidated request to reset the shared live Raft cluster with a deterministic seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RaftResetRequest {
    #[ts(type = "number")]
    pub seed: u64,
}

/// Single tick-stamped fault action inside a recorded live timeline or custom replay schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RaftScheduledFault {
    pub at_ms: u32,
    pub action: RaftChaosAction,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StrictRaftScheduledFault {
    at_ms: u32,
    action: StrictRaftChaosAction,
}

impl From<StrictRaftScheduledFault> for RaftScheduledFault {
    fn from(value: StrictRaftScheduledFault) -> Self {
        Self {
            at_ms: value.at_ms,
            action: value.action.into(),
        }
    }
}

/// Unvalidated request to execute a private isolated deterministic Raft replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RaftReplayRequest {
    #[ts(type = "number")]
    pub seed: u64,
    pub preset: RaftScenarioPreset,
    pub horizon_ms: u32,
    pub schedule: Vec<RaftScheduledFault>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StrictRaftReplayRequest {
    seed: u64,
    preset: RaftScenarioPreset,
    horizon_ms: u32,
    schedule: Vec<StrictRaftScheduledFault>,
}

impl From<StrictRaftReplayRequest> for RaftReplayRequest {
    fn from(value: StrictRaftReplayRequest) -> Self {
        Self {
            seed: value.seed,
            preset: value.preset,
            horizon_ms: value.horizon_ms,
            schedule: value.schedule.into_iter().map(Into::into).collect(),
        }
    }
}

/// Bounds- and ASCII-validated Raft chaos/proposal command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedRaftAction {
    KillLeader,
    KillNode {
        node_id: u8,
    },
    RestartNode {
        node_id: u8,
    },
    RestartAll,
    Partition3v2,
    HealNetwork,
    SetNetworkFaults {
        delay_ms: u32,
        drop_rate_pct: u8,
    },
    Propose {
        command: String,
        target_node: Option<u8>,
    },
}

impl ValidatedRaftAction {
    /// Converts this validated action back into its serializable wire representation.
    #[must_use]
    pub fn to_wire(&self) -> RaftChaosAction {
        match self {
            Self::KillLeader => RaftChaosAction::KillLeader,
            Self::KillNode { node_id } => RaftChaosAction::KillNode { node_id: *node_id },
            Self::RestartNode { node_id } => RaftChaosAction::RestartNode { node_id: *node_id },
            Self::RestartAll => RaftChaosAction::RestartAll,
            Self::Partition3v2 => RaftChaosAction::Partition3v2,
            Self::HealNetwork => RaftChaosAction::HealNetwork,
            Self::SetNetworkFaults {
                delay_ms,
                drop_rate_pct,
            } => RaftChaosAction::SetNetworkFaults {
                delay_ms: *delay_ms,
                drop_rate_pct: *drop_rate_pct,
            },
            Self::Propose {
                command,
                target_node,
            } => RaftChaosAction::Propose {
                command: command.clone(),
                target_node: *target_node,
            },
        }
    }
}

impl TryFrom<RaftChaosAction> for ValidatedRaftAction {
    type Error = ProtocolError;

    fn try_from(req: RaftChaosAction) -> Result<Self, Self::Error> {
        match req {
            RaftChaosAction::KillLeader => Ok(Self::KillLeader),
            RaftChaosAction::KillNode { node_id } => {
                check_node_id("node_id", node_id)?;
                Ok(Self::KillNode { node_id })
            }
            RaftChaosAction::RestartNode { node_id } => {
                check_node_id("node_id", node_id)?;
                Ok(Self::RestartNode { node_id })
            }
            RaftChaosAction::RestartAll => Ok(Self::RestartAll),
            RaftChaosAction::Partition3v2 => Ok(Self::Partition3v2),
            RaftChaosAction::HealNetwork => Ok(Self::HealNetwork),
            RaftChaosAction::SetNetworkFaults {
                delay_ms,
                drop_rate_pct,
            } => {
                if delay_ms > RAFT_MAX_DELAY_MS {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "delay_ms",
                        actual: u64::from(delay_ms),
                        min: 0,
                        max: u64::from(RAFT_MAX_DELAY_MS),
                    });
                }
                if drop_rate_pct > RAFT_MAX_DROP_RATE_PCT {
                    return Err(ProtocolError::FieldOutOfBounds {
                        field: "drop_rate_pct",
                        actual: u64::from(drop_rate_pct),
                        min: 0,
                        max: u64::from(RAFT_MAX_DROP_RATE_PCT),
                    });
                }
                Ok(Self::SetNetworkFaults {
                    delay_ms,
                    drop_rate_pct,
                })
            }
            RaftChaosAction::Propose {
                command,
                target_node,
            } => {
                let command = validate_ascii_field(
                    "command",
                    &command,
                    RAFT_MIN_COMMAND_BYTES,
                    RAFT_MAX_COMMAND_BYTES,
                )?;
                if let Some(id) = target_node {
                    check_node_id("target_node", id)?;
                }
                Ok(Self::Propose {
                    command,
                    target_node,
                })
            }
        }
    }
}

/// Bounds-checked shared cluster reset request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedRaftReset {
    seed: u64,
}

impl ValidatedRaftReset {
    /// Deterministic 64-bit seed (`0..=MAX_SAFE_JS_INT`).
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }
}

impl TryFrom<RaftResetRequest> for ValidatedRaftReset {
    type Error = ProtocolError;

    fn try_from(req: RaftResetRequest) -> Result<Self, Self::Error> {
        check_safe_u64("seed", req.seed)?;
        Ok(Self { seed: req.seed })
    }
}

/// Bounds-checked scheduled fault action for isolated deterministic replays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRaftScheduledFault {
    at_ms: u32,
    action: ValidatedRaftAction,
}

impl ValidatedRaftScheduledFault {
    /// Virtual timestamp in milliseconds at which this fault fires.
    #[must_use]
    pub const fn at_ms(&self) -> u32 {
        self.at_ms
    }

    /// Validated chaos or proposal action.
    #[must_use]
    pub const fn action(&self) -> &ValidatedRaftAction {
        &self.action
    }
}

/// Bounds-checked isolated deterministic Raft replay command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRaftReplay {
    seed: u64,
    preset: RaftScenarioPreset,
    horizon_ms: u32,
    schedule: Vec<ValidatedRaftScheduledFault>,
}

impl ValidatedRaftReplay {
    /// Deterministic 64-bit simulation seed (`0..=MAX_SAFE_JS_INT`).
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Built-in preset or `CustomSchedule`.
    #[must_use]
    pub const fn preset(&self) -> RaftScenarioPreset {
        self.preset
    }

    /// Virtual simulation duration in milliseconds (`100..=10,000`).
    #[must_use]
    pub const fn horizon_ms(&self) -> u32 {
        self.horizon_ms
    }

    /// Validated custom fault schedule (empty for built-in presets, `<= 16` items for `CustomSchedule`).
    #[must_use]
    pub fn schedule(&self) -> &[ValidatedRaftScheduledFault] {
        &self.schedule
    }
}

impl TryFrom<RaftReplayRequest> for ValidatedRaftReplay {
    type Error = ProtocolError;

    fn try_from(req: RaftReplayRequest) -> Result<Self, Self::Error> {
        check_safe_u64("seed", req.seed)?;
        if !(RAFT_MIN_REPLAY_HORIZON_MS..=RAFT_MAX_REPLAY_HORIZON_MS).contains(&req.horizon_ms) {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "horizon_ms",
                actual: u64::from(req.horizon_ms),
                min: u64::from(RAFT_MIN_REPLAY_HORIZON_MS),
                max: u64::from(RAFT_MAX_REPLAY_HORIZON_MS),
            });
        }
        if req.schedule.len() > RAFT_MAX_REPLAY_ACTIONS {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "schedule",
                actual: req.schedule.len() as u64,
                min: 0,
                max: RAFT_MAX_REPLAY_ACTIONS as u64,
            });
        }
        if req.preset != RaftScenarioPreset::CustomSchedule && !req.schedule.is_empty() {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "schedule",
                actual: req.schedule.len() as u64,
                min: 0,
                max: 0,
            });
        }

        let mut validated_schedule = Vec::with_capacity(req.schedule.len());
        for item in req.schedule {
            if item.at_ms > req.horizon_ms {
                return Err(ProtocolError::FieldOutOfBounds {
                    field: "at_ms",
                    actual: u64::from(item.at_ms),
                    min: 0,
                    max: u64::from(req.horizon_ms),
                });
            }
            let action = ValidatedRaftAction::try_from(item.action)?;
            validated_schedule.push(ValidatedRaftScheduledFault {
                at_ms: item.at_ms,
                action,
            });
        }

        Ok(Self {
            seed: req.seed,
            preset: req.preset,
            horizon_ms: req.horizon_ms,
            schedule: validated_schedule,
        })
    }
}

/// Single replicated log entry on a Raft node (`1`-based `index`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftLogEntry {
    pub index: u32,
    pub term: u32,
    pub command: String,
}

/// Observable per-node snapshot in the 5-node Raft cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftNodeView {
    pub node_id: u8,
    pub role: RaftRole,
    pub term: u32,
    pub voted_for: Option<u8>,
    pub leader_id: Option<u8>,
    pub alive: bool,
    /// `0` = majority/default group; `1` = isolated 2-node minority during `Partition3v2`.
    pub partition_group: u8,
    pub election_elapsed_ms: u32,
    pub election_timeout_ms: u32,
    pub commit_index: u32,
    pub last_log_index: u32,
    pub last_log_term: u32,
    pub log: Vec<RaftLogEntry>,
}

/// Visual summary of an in-flight virtual network RPC packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftPacketView {
    #[ts(type = "number")]
    pub packet_id: u64,
    pub from: u8,
    pub to: u8,
    pub kind: RaftRpcKind,
    pub term: u32,
    pub sent_at_ms: u32,
    pub deliver_at_ms: u32,
    pub entries_count: u8,
    pub granted_or_ok: Option<bool>,
}

/// Structured consensus or fault-injection trace event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftEventRecord {
    #[ts(type = "number")]
    pub seq: u64,
    pub at_ms: u32,
    pub term: u32,
    pub node_id: Option<u8>,
    pub kind: RaftEventKind,
    pub summary: String,
}

/// Live 5-node Raft cluster snapshot broadcast to connected `/lab` spectators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftStateSnapshot {
    #[ts(type = "number")]
    pub seed: u64,
    pub tick_ms: u32,
    pub state_digest_hex: String,
    pub partition_active: bool,
    pub delay_ms: u32,
    pub drop_rate_pct: u8,
    pub alive_count: u8,
    pub quorum_available: bool,
    pub current_leader: Option<u8>,
    pub highest_term: u32,
    pub committed_count: u32,
    pub elections_started: u32,
    pub leader_changes: u32,
    pub rollbacks_count: u32,
    #[ts(type = "number")]
    pub packets_sent: u64,
    #[ts(type = "number")]
    pub packets_delivered: u64,
    #[ts(type = "number")]
    pub packets_dropped_partition: u64,
    #[ts(type = "number")]
    pub packets_dropped_fault: u64,
    #[ts(type = "number")]
    pub packets_dropped_overflow: u64,
    pub inflight_count: u16,
    pub nodes: Vec<RaftNodeView>,
    pub inflight_packets: Vec<RaftPacketView>,
    pub recent_events: Vec<RaftEventRecord>,
    pub recorded_faults: Vec<RaftScheduledFault>,
}

/// Direct acknowledgement returned to the requester after applying a live Raft action or reset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftActionAck {
    pub action_label: String,
    pub at_ms: u32,
    pub term: u32,
    pub affected_node: Option<u8>,
    pub log_index: Option<u32>,
    pub committed: bool,
}

/// Direct result returned privately to the requester after an isolated deterministic seed replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RaftReplayOutcome {
    #[ts(type = "number")]
    pub seed: u64,
    pub preset: RaftScenarioPreset,
    pub horizon_ms: u32,
    #[ts(type = "number")]
    pub elapsed_us: u64,
    pub state_digest_hex: String,
    pub final_term: u32,
    pub final_leader: Option<u8>,
    pub committed_count: u32,
    pub elections_started: u32,
    pub leader_changes: u32,
    pub rollbacks_count: u32,
    #[ts(type = "number")]
    pub packets_sent: u64,
    #[ts(type = "number")]
    pub packets_delivered: u64,
    #[ts(type = "number")]
    pub packets_dropped: u64,
    pub safety_verified: bool,
    pub final_nodes: Vec<RaftNodeView>,
    pub trace: Vec<RaftEventRecord>,
}

pub(crate) fn validate_raft_snapshot(s: &RaftStateSnapshot) -> Result<(), ProtocolError> {
    check_safe_u64("seed", s.seed)?;
    check_digest_hex("state_digest_hex", &s.state_digest_hex)?;
    if s.delay_ms > RAFT_MAX_DELAY_MS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "delay_ms",
            actual: u64::from(s.delay_ms),
            min: 0,
            max: u64::from(RAFT_MAX_DELAY_MS),
        });
    }
    if s.drop_rate_pct > RAFT_MAX_DROP_RATE_PCT {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "drop_rate_pct",
            actual: u64::from(s.drop_rate_pct),
            min: 0,
            max: u64::from(RAFT_MAX_DROP_RATE_PCT),
        });
    }
    if s.alive_count > RAFT_NODE_COUNT {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "alive_count",
            actual: u64::from(s.alive_count),
            min: 0,
            max: u64::from(RAFT_NODE_COUNT),
        });
    }
    if let Some(leader) = s.current_leader {
        check_node_id("current_leader", leader)?;
    }
    check_safe_u64("packets_sent", s.packets_sent)?;
    check_safe_u64("packets_delivered", s.packets_delivered)?;
    check_safe_u64("packets_dropped_partition", s.packets_dropped_partition)?;
    check_safe_u64("packets_dropped_fault", s.packets_dropped_fault)?;
    check_safe_u64("packets_dropped_overflow", s.packets_dropped_overflow)?;
    if usize::from(s.inflight_count) > RAFT_MAX_INFLIGHT_PACKETS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "inflight_count",
            actual: u64::from(s.inflight_count),
            min: 0,
            max: RAFT_MAX_INFLIGHT_PACKETS as u64,
        });
    }

    if s.nodes.len() != usize::from(RAFT_NODE_COUNT) {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "nodes",
            actual: s.nodes.len() as u64,
            min: u64::from(RAFT_NODE_COUNT),
            max: u64::from(RAFT_NODE_COUNT),
        });
    }
    for node in &s.nodes {
        validate_raft_node(node)?;
    }
    if s.inflight_packets.len() > RAFT_SNAPSHOT_PACKETS_CAP {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "inflight_packets",
            actual: s.inflight_packets.len() as u64,
            min: 0,
            max: RAFT_SNAPSHOT_PACKETS_CAP as u64,
        });
    }
    for pkt in &s.inflight_packets {
        validate_raft_packet(pkt)?;
    }
    if s.recent_events.len() > RAFT_RECENT_EVENTS_CAP {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "recent_events",
            actual: s.recent_events.len() as u64,
            min: 0,
            max: RAFT_RECENT_EVENTS_CAP as u64,
        });
    }
    for ev in &s.recent_events {
        validate_raft_event(ev)?;
    }
    if s.recorded_faults.len() > RAFT_MAX_REPLAY_ACTIONS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "recorded_faults",
            actual: s.recorded_faults.len() as u64,
            min: 0,
            max: RAFT_MAX_REPLAY_ACTIONS as u64,
        });
    }
    for fault in &s.recorded_faults {
        let _ = ValidatedRaftAction::try_from(fault.action.clone())?;
    }
    Ok(())
}

pub(crate) fn validate_raft_action_ack(a: &RaftActionAck) -> Result<(), ProtocolError> {
    if a.action_label.is_empty() || a.action_label.len() > RAFT_MAX_ACTION_LABEL_BYTES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "action_label",
            actual: a.action_label.len() as u64,
            min: 1,
            max: RAFT_MAX_ACTION_LABEL_BYTES as u64,
        });
    }
    if let Some(id) = a.affected_node {
        check_node_id("affected_node", id)?;
    }
    Ok(())
}

pub(crate) fn validate_raft_replay_outcome(r: &RaftReplayOutcome) -> Result<(), ProtocolError> {
    check_safe_u64("seed", r.seed)?;
    if !(RAFT_MIN_REPLAY_HORIZON_MS..=RAFT_MAX_REPLAY_HORIZON_MS).contains(&r.horizon_ms) {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "horizon_ms",
            actual: u64::from(r.horizon_ms),
            min: u64::from(RAFT_MIN_REPLAY_HORIZON_MS),
            max: u64::from(RAFT_MAX_REPLAY_HORIZON_MS),
        });
    }
    check_safe_u64("elapsed_us", r.elapsed_us)?;
    check_digest_hex("state_digest_hex", &r.state_digest_hex)?;
    if let Some(leader) = r.final_leader {
        check_node_id("final_leader", leader)?;
    }
    check_safe_u64("packets_sent", r.packets_sent)?;
    check_safe_u64("packets_delivered", r.packets_delivered)?;
    check_safe_u64("packets_dropped", r.packets_dropped)?;
    if r.final_nodes.len() != usize::from(RAFT_NODE_COUNT) {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "final_nodes",
            actual: r.final_nodes.len() as u64,
            min: u64::from(RAFT_NODE_COUNT),
            max: u64::from(RAFT_NODE_COUNT),
        });
    }
    for node in &r.final_nodes {
        validate_raft_node(node)?;
    }
    if r.trace.len() > RAFT_MAX_REPLAY_EVENTS {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "trace",
            actual: r.trace.len() as u64,
            min: 0,
            max: RAFT_MAX_REPLAY_EVENTS as u64,
        });
    }
    for ev in &r.trace {
        validate_raft_event(ev)?;
    }
    Ok(())
}

fn validate_raft_node(node: &RaftNodeView) -> Result<(), ProtocolError> {
    check_node_id("node_id", node.node_id)?;
    if let Some(v) = node.voted_for {
        check_node_id("voted_for", v)?;
    }
    if let Some(l) = node.leader_id {
        check_node_id("leader_id", l)?;
    }
    if node.partition_group > 1 {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "partition_group",
            actual: u64::from(node.partition_group),
            min: 0,
            max: 1,
        });
    }
    if node.log.len() > RAFT_MAX_LOG_ENTRIES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "log",
            actual: node.log.len() as u64,
            min: 0,
            max: RAFT_MAX_LOG_ENTRIES as u64,
        });
    }
    if usize::try_from(node.commit_index).unwrap_or(usize::MAX) > node.log.len() {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "commit_index",
            actual: u64::from(node.commit_index),
            min: 0,
            max: node.log.len() as u64,
        });
    }
    let expected_last_idx = u32::try_from(node.log.len()).unwrap_or(u32::MAX);
    if node.last_log_index != expected_last_idx {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "last_log_index",
            actual: u64::from(node.last_log_index),
            min: u64::from(expected_last_idx),
            max: u64::from(expected_last_idx),
        });
    }
    let expected_last_term = node.log.last().map_or(0, |e| e.term);
    if node.last_log_term != expected_last_term {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "last_log_term",
            actual: u64::from(node.last_log_term),
            min: u64::from(expected_last_term),
            max: u64::from(expected_last_term),
        });
    }
    for (idx, entry) in node.log.iter().enumerate() {
        let expected_index = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        if entry.index != expected_index {
            return Err(ProtocolError::FieldOutOfBounds {
                field: "entry.index",
                actual: u64::from(entry.index),
                min: u64::from(expected_index),
                max: u64::from(expected_index),
            });
        }
        let _ = validate_ascii_field(
            "entry.command",
            &entry.command,
            RAFT_MIN_COMMAND_BYTES,
            RAFT_MAX_COMMAND_BYTES,
        )?;
    }
    Ok(())
}

fn validate_raft_packet(pkt: &RaftPacketView) -> Result<(), ProtocolError> {
    check_safe_u64("packet_id", pkt.packet_id)?;
    check_node_id("from", pkt.from)?;
    check_node_id("to", pkt.to)?;
    Ok(())
}

fn validate_raft_event(ev: &RaftEventRecord) -> Result<(), ProtocolError> {
    check_safe_u64("seq", ev.seq)?;
    if let Some(id) = ev.node_id {
        check_node_id("node_id", id)?;
    }
    if ev.summary.len() > RAFT_MAX_EVENT_SUMMARY_BYTES {
        return Err(ProtocolError::FieldOutOfBounds {
            field: "summary",
            actual: ev.summary.len() as u64,
            min: 0,
            max: RAFT_MAX_EVENT_SUMMARY_BYTES as u64,
        });
    }
    Ok(())
}

fn check_node_id(field: &'static str, id: u8) -> Result<(), ProtocolError> {
    if !(1..=RAFT_NODE_COUNT).contains(&id) {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: u64::from(id),
            min: 1,
            max: u64::from(RAFT_NODE_COUNT),
        });
    }
    Ok(())
}

fn check_digest_hex(field: &'static str, hex: &str) -> Result<(), ProtocolError> {
    if hex.len() != RAFT_DIGEST_HEX_LEN
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: hex.len() as u64,
            min: RAFT_DIGEST_HEX_LEN as u64,
            max: RAFT_DIGEST_HEX_LEN as u64,
        });
    }
    Ok(())
}

fn check_safe_u64(field: &'static str, value: u64) -> Result<(), ProtocolError> {
    if value > MAX_SAFE_JS_INT {
        return Err(ProtocolError::FieldOutOfBounds {
            field,
            actual: value,
            min: 0,
            max: MAX_SAFE_JS_INT,
        });
    }
    Ok(())
}
