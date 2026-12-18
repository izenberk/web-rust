//! Deterministic 5-node Raft cluster orchestration, chaos injection, and safety verifier.

use std::collections::{BTreeMap, VecDeque};

use protocol_schema::{
    RAFT_MAX_EVENT_SUMMARY_BYTES, RAFT_MAX_REPLAY_ACTIONS, RAFT_NODE_COUNT, RAFT_QUORUM_SIZE,
    RAFT_RECENT_EVENTS_CAP, RAFT_TICK_MS, RaftActionAck, RaftEventKind, RaftEventRecord,
    RaftLogEntry, RaftRole, RaftScheduledFault, RaftStateSnapshot, ValidatedRaftAction,
};

use crate::error::ConsensusError;
use crate::network::{SendOutcome, VirtualNetwork};
use crate::node::{NodeState, OutboundRpc, TickEffect};
use crate::prng::{Fnv1a64, SplitMix64};

/// Self-contained deterministic 5-node Raft consensus simulation cluster.
#[derive(Debug, Clone)]
pub struct RaftCluster {
    seed: u64,
    prng: SplitMix64,
    tick_ms: u32,
    nodes: [NodeState; 5],
    network: VirtualNetwork,
    elections_started: u32,
    leader_changes: u32,
    rollbacks_count: u32,
    last_observed_leader: Option<u8>,
    next_event_seq: u64,
    recent_events: VecDeque<RaftEventRecord>,
    recorded_faults: VecDeque<RaftScheduledFault>,
    leaders_by_term: BTreeMap<u32, u8>,
    election_safety_violation: Option<String>,
    max_commit_index: [u32; 5],
    committed_history: BTreeMap<u32, (u32, String)>,
}

impl RaftCluster {
    /// Creates a fresh 5-node Raft cluster at virtual time `0 ms` seeded from `seed`.
    #[must_use]
    pub fn new_seeded(seed: u64) -> Self {
        let mut prng = SplitMix64::new(seed);
        let nodes = [
            NodeState::new(1, &mut prng),
            NodeState::new(2, &mut prng),
            NodeState::new(3, &mut prng),
            NodeState::new(4, &mut prng),
            NodeState::new(5, &mut prng),
        ];
        Self {
            seed,
            prng,
            tick_ms: 0,
            nodes,
            network: VirtualNetwork::new(),
            elections_started: 0,
            leader_changes: 0,
            rollbacks_count: 0,
            last_observed_leader: None,
            next_event_seq: 1,
            recent_events: VecDeque::with_capacity(RAFT_RECENT_EVENTS_CAP),
            recorded_faults: VecDeque::with_capacity(RAFT_MAX_REPLAY_ACTIONS),
            leaders_by_term: BTreeMap::new(),
            election_safety_violation: None,
            max_commit_index: [0; 5],
            committed_history: BTreeMap::new(),
        }
    }

    /// Creates a server-boot live cluster from `seed`, advancing until Term 1 elects a leader
    /// and committing `2` deterministic seed commands so tab `04` never opens blank.
    #[must_use]
    pub fn new_warmed(seed: u64) -> Self {
        let mut cluster = Self::new_seeded(seed);
        cluster.advance_ms(400);
        let _ = cluster.apply_action(&ValidatedRaftAction::Propose {
            command: "init=raft-v1".to_owned(),
            target_node: None,
        });
        cluster.advance_ms(120);
        let _ = cluster.apply_action(&ValidatedRaftAction::Propose {
            command: "quorum=3of5".to_owned(),
            target_node: None,
        });
        cluster.advance_ms(120);
        cluster
    }

    /// Resets the entire cluster cleanly to tick `0` with a new deterministic `seed`.
    pub fn reset(&mut self, seed: u64) -> RaftActionAck {
        *self = Self::new_seeded(seed);
        self.push_event(
            None,
            RaftEventKind::ClusterReset,
            format!("cluster reset with seed {seed}"),
        );
        RaftActionAck {
            action_label: format!("reset(seed={seed})"),
            at_ms: self.tick_ms,
            term: self.highest_term(),
            affected_node: None,
            log_index: None,
            committed: false,
        }
    }

    /// Current virtual clock in milliseconds.
    #[must_use]
    pub const fn tick_ms(&self) -> u32 {
        self.tick_ms
    }

    /// Active deterministic 64-bit seed.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Read-only access to the fixed 5-node array.
    #[must_use]
    pub const fn nodes(&self) -> &[NodeState; 5] {
        &self.nodes
    }

    /// Read-only access to the virtual network router.
    #[must_use]
    pub const fn network(&self) -> &VirtualNetwork {
        &self.network
    }

    /// Advances virtual time by one deterministic `RAFT_TICK_MS` (`10 ms`) step.
    pub fn step_tick(&mut self) {
        self.tick_ms = self.tick_ms.saturating_add(RAFT_TICK_MS);
        let mut outbound: Vec<OutboundRpc> = Vec::new();

        // 1. Deliver due virtual packets in deterministic (deliver_at_ms, packet_id) order.
        let due_packets = self.network.drain_due(self.tick_ms);
        for pkt in due_packets {
            let target_idx = usize::from(pkt.to.saturating_sub(1));
            let Some(node) = self.nodes.get_mut(target_idx) else {
                continue;
            };
            let effect = node.handle_rpc(pkt.from, pkt.rpc, &mut self.prng, &mut outbound);
            let node_id = node.node_id;
            let node_term = node.current_term;

            if effect.became_leader {
                if let Some(&prev_leader) = self.leaders_by_term.get(&node_term) {
                    if prev_leader != node_id && self.election_safety_violation.is_none() {
                        self.election_safety_violation = Some(format!(
                            "election safety violated in term {node_term}: N{prev_leader} and N{node_id} both won"
                        ));
                    }
                } else {
                    self.leaders_by_term.insert(node_term, node_id);
                }
                if self.last_observed_leader != Some(node_id) {
                    self.leader_changes = self.leader_changes.saturating_add(1);
                    self.last_observed_leader = Some(node_id);
                }
                self.push_event(
                    Some(node_id),
                    RaftEventKind::LeaderElected,
                    format!("N{node_id} won election for term {node_term} (quorum 3/5)"),
                );
            }
            if effect.rolled_back_entries > 0 {
                self.rollbacks_count = self
                    .rollbacks_count
                    .saturating_add(effect.rolled_back_entries);
                self.push_event(
                    Some(node_id),
                    RaftEventKind::LogRolledBack,
                    format!(
                        "N{node_id} truncated {} conflicting uncommitted entr{}",
                        effect.rolled_back_entries,
                        if effect.rolled_back_entries == 1 {
                            "y"
                        } else {
                            "ies"
                        }
                    ),
                );
            }
            if let Some((old_c, new_c)) = effect.commit_advanced {
                self.record_committed_range(node_id, old_c, new_c);
            }
            if let Some(high) = self.max_commit_index.get_mut(target_idx)
                && let Some(n) = self.nodes.get(target_idx)
                && n.commit_index > *high
            {
                *high = n.commit_index;
            }
        }

        // 2. Advance each node's election / heartbeat timer in fixed deterministic order 1..=5.
        for idx in 0..usize::from(RAFT_NODE_COUNT) {
            let tick_eff = if let Some(node) = self.nodes.get_mut(idx) {
                node.step_timer(&mut self.prng, &mut outbound)
            } else {
                TickEffect::None
            };
            if let TickEffect::ElectionStarted { new_term } = tick_eff {
                let node_id = u8::try_from(idx + 1).unwrap_or(1);
                self.elections_started = self.elections_started.saturating_add(1);
                self.push_event(
                    Some(node_id),
                    RaftEventKind::ElectionStarted,
                    format!("N{node_id} started election for term {new_term}"),
                );
            }
        }

        // 3. Enqueue emitted RPCs into the virtual network router.
        let mut overflow_dropped = false;
        for rpc in outbound {
            if matches!(
                self.network.send(self.tick_ms, rpc, &mut self.prng),
                SendOutcome::DroppedOverflow
            ) {
                overflow_dropped = true;
            }
        }
        if overflow_dropped {
            self.push_event(
                None,
                RaftEventKind::PacketDropped,
                "virtual network queue reached 256-packet cap; overflow dropped".to_owned(),
            );
        }
    }

    /// Advances virtual time by `duration_ms` (rounded down to whole `10 ms` ticks).
    pub fn advance_ms(&mut self, duration_ms: u32) {
        let ticks = duration_ms / RAFT_TICK_MS;
        for _ in 0..ticks {
            self.step_tick();
        }
    }

    /// Applies a validated interactive chaos or proposal command immediately at `self.tick_ms`.
    pub fn apply_action(
        &mut self,
        action: &ValidatedRaftAction,
    ) -> Result<RaftActionAck, ConsensusError> {
        let ack = match action {
            ValidatedRaftAction::KillLeader => {
                let leader_id = self.current_leader().ok_or(ConsensusError::NoLeader)?;
                self.kill_node_inner(leader_id)?;
                RaftActionAck {
                    action_label: format!("kill_leader(N{leader_id})"),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: Some(leader_id),
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::KillNode { node_id } => {
                self.kill_node_inner(*node_id)?;
                RaftActionAck {
                    action_label: format!("kill_node(N{node_id})"),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: Some(*node_id),
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::RestartNode { node_id } => {
                let idx = node_index(*node_id)?;
                if let Some(node) = self.nodes.get_mut(idx) {
                    node.restart(&mut self.prng);
                }
                self.push_event(
                    Some(*node_id),
                    RaftEventKind::NodeRestarted,
                    format!("N{node_id} restarted as follower"),
                );
                RaftActionAck {
                    action_label: format!("restart_node(N{node_id})"),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: Some(*node_id),
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::RestartAll => {
                let mut restarted = 0u8;
                for node in &mut self.nodes {
                    if !node.alive {
                        node.restart(&mut self.prng);
                        restarted = restarted.saturating_add(1);
                    }
                }
                self.push_event(
                    None,
                    RaftEventKind::NodeRestarted,
                    format!("restarted all crashed nodes ({restarted} recovered)"),
                );
                RaftActionAck {
                    action_label: "restart_all".to_owned(),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: None,
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::Partition3v2 => {
                let (min_a, min_b) = if let Some(leader) = self.current_leader() {
                    let partner = (leader % RAFT_NODE_COUNT).saturating_add(1);
                    (leader, partner)
                } else {
                    (4, 5)
                };
                self.network.apply_partition_3v2(min_a, min_b);
                self.push_event(
                    None,
                    RaftEventKind::Partitioned,
                    format!("network split 3v2: minority {{N{min_a}, N{min_b}}} isolated"),
                );
                RaftActionAck {
                    action_label: format!("partition_3v2(N{min_a},N{min_b})"),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: None,
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::HealNetwork => {
                self.network.heal();
                self.push_event(
                    None,
                    RaftEventKind::Healed,
                    "network partition healed; all 5 nodes reconnected".to_owned(),
                );
                RaftActionAck {
                    action_label: "heal_network".to_owned(),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: None,
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::SetNetworkFaults {
                delay_ms,
                drop_rate_pct,
            } => {
                self.network.set_faults(*delay_ms, *drop_rate_pct);
                self.push_event(
                    None,
                    RaftEventKind::FaultConfigChanged,
                    format!("virtual link faults set: delay={delay_ms}ms drop={drop_rate_pct}%"),
                );
                RaftActionAck {
                    action_label: format!("faults(delay={delay_ms}ms,drop={drop_rate_pct}%)"),
                    at_ms: self.tick_ms,
                    term: self.highest_term(),
                    affected_node: None,
                    log_index: None,
                    committed: false,
                }
            }
            ValidatedRaftAction::Propose {
                command,
                target_node,
            } => {
                let leader_id = match target_node {
                    Some(id) => {
                        let idx = node_index(*id)?;
                        let is_leader = self
                            .nodes
                            .get(idx)
                            .is_some_and(|n| n.alive && n.role == RaftRole::Leader);
                        if !is_leader {
                            return Err(ConsensusError::NoLeader);
                        }
                        *id
                    }
                    None => self.current_leader().ok_or(ConsensusError::NoLeader)?,
                };
                let idx = node_index(leader_id)?;
                let mut outbound = Vec::new();
                let (log_index, term) = {
                    let node = self
                        .nodes
                        .get_mut(idx)
                        .ok_or(ConsensusError::InvalidNode { node_id: leader_id })?;
                    let log_index = node.propose(command.clone(), &mut outbound)?;
                    (log_index, node.current_term)
                };
                for rpc in outbound {
                    let _ = self.network.send(self.tick_ms, rpc, &mut self.prng);
                }
                self.push_event(
                    Some(leader_id),
                    RaftEventKind::ClientProposed,
                    format!("N{leader_id} appended #{log_index} '{command}' (term {term})"),
                );
                RaftActionAck {
                    action_label: format!("propose({command})"),
                    at_ms: self.tick_ms,
                    term,
                    affected_node: Some(leader_id),
                    log_index: Some(log_index),
                    committed: false,
                }
            }
        };

        self.record_fault(action);
        Ok(ack)
    }

    /// Returns the highest-term alive `Leader` (if any exists).
    #[must_use]
    pub fn current_leader(&self) -> Option<u8> {
        self.nodes
            .iter()
            .filter(|n| n.alive && n.role == RaftRole::Leader)
            .max_by_key(|n| (n.current_term, n.node_id))
            .map(|n| n.node_id)
    }

    /// Highest term seen across all 5 nodes.
    #[must_use]
    pub fn highest_term(&self) -> u32 {
        self.nodes.iter().map(|n| n.current_term).max().unwrap_or(0)
    }

    /// Maximum `commit_index` observed across all 5 nodes.
    #[must_use]
    pub fn committed_count(&self) -> u32 {
        self.nodes.iter().map(|n| n.commit_index).max().unwrap_or(0)
    }

    /// Number of currently alive nodes (`0..=5`).
    #[must_use]
    pub fn alive_count(&self) -> u8 {
        self.nodes
            .iter()
            .filter(|n| n.alive)
            .count()
            .try_into()
            .unwrap_or(0)
    }

    /// Returns `true` if any single partition group contains at least `RAFT_QUORUM_SIZE` (`3`) alive nodes.
    #[must_use]
    pub fn quorum_available(&self) -> bool {
        if !self.network.partition_active {
            return self.alive_count() >= RAFT_QUORUM_SIZE;
        }
        let mut g0: u8 = 0;
        let mut g1: u8 = 0;
        for n in &self.nodes {
            if !n.alive {
                continue;
            }
            if self.network.group_of(n.node_id) == 0 {
                g0 = g0.saturating_add(1);
            } else {
                g1 = g1.saturating_add(1);
            }
        }
        g0 >= RAFT_QUORUM_SIZE || g1 >= RAFT_QUORUM_SIZE
    }

    /// Verifies all core Raft safety invariants on the current cluster state:
    /// 1. **Election Safety:** At most 1 distinct leader ever elected per term.
    /// 2. **Log Matching:** Equal `(index, term)` implies identical prefix through `index`.
    /// 3. **Leader Completeness & Commit Consistency:** No committed entry is ever overwritten or disagreed upon.
    pub fn verify_safety_invariants(&self) -> Result<(), String> {
        // 0. Check latched same-tick / historical Election Safety violations.
        if let Some(err) = &self.election_safety_violation {
            return Err(err.clone());
        }

        // 1. Election Safety, Commit Monotonicity, and bounds across all 5 nodes.
        let mut live_leaders_by_term: BTreeMap<u32, u8> = BTreeMap::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            let prev_high = self.max_commit_index.get(idx).copied().unwrap_or(0);
            if node.commit_index < prev_high {
                return Err(format!(
                    "commit monotonicity violated on N{}: commit_index {} regressed below {}",
                    node.node_id, node.commit_index, prev_high
                ));
            }
            if node.alive && node.role == RaftRole::Leader {
                if let Some(&prev) = live_leaders_by_term.get(&node.current_term)
                    && prev != node.node_id
                {
                    return Err(format!(
                        "election safety violated in term {}: both N{prev} and N{} are leader",
                        node.current_term, node.node_id
                    ));
                }
                live_leaders_by_term.insert(node.current_term, node.node_id);

                if let Some(&recorded) = self.leaders_by_term.get(&node.current_term)
                    && recorded != node.node_id
                {
                    return Err(format!(
                        "historical election safety violated in term {}: N{recorded} vs N{}",
                        node.current_term, node.node_id
                    ));
                }
            }
            if usize::try_from(node.commit_index).unwrap_or(usize::MAX) > node.log.len() {
                return Err(format!(
                    "node N{} commit_index {} exceeds log length {}",
                    node.node_id,
                    node.commit_index,
                    node.log.len()
                ));
            }
        }

        // 2. Log Matching across every pair of nodes.
        for a in &self.nodes {
            for b in &self.nodes {
                if a.node_id >= b.node_id {
                    continue;
                }
                let shared_len = a.log.len().min(b.log.len());
                let mut highest_same_term: Option<usize> = None;
                for pos in 0..shared_len {
                    if let (Some(ea), Some(eb)) = (a.log.get(pos), b.log.get(pos))
                        && ea.term == eb.term
                    {
                        highest_same_term = Some(pos);
                    }
                }
                if let Some(limit) = highest_same_term {
                    for pos in 0..=limit {
                        if let (Some(ea), Some(eb)) = (a.log.get(pos), b.log.get(pos))
                            && (ea.term != eb.term || ea.command != eb.command)
                        {
                            return Err(format!(
                                "log matching violated between N{} and N{} at index {}",
                                a.node_id,
                                b.node_id,
                                pos + 1
                            ));
                        }
                    }
                }

                // 3a. Committed prefix agreement between every pair of nodes.
                let shared_commit =
                    usize::try_from(a.commit_index.min(b.commit_index)).unwrap_or(0);
                for pos in 0..shared_commit {
                    if let (Some(ea), Some(eb)) = (a.log.get(pos), b.log.get(pos))
                        && (ea.term != eb.term || ea.command != eb.command)
                    {
                        return Err(format!(
                            "state machine safety violated between N{} and N{} at committed index {}",
                            a.node_id,
                            b.node_id,
                            pos + 1
                        ));
                    }
                }
            }
        }

        // 3b. Historical committed entries never change on any node whose commit_index covers them,
        //     AND Leader Completeness (Figure 3): if an entry is committed in `expected_term`,
        //     every alive Leader with `current_term >= expected_term` must contain it in its log
        //     (a stale partitioned lower-term leader from before the commit is excluded until heal).
        for (&idx, (expected_term, expected_cmd)) in &self.committed_history {
            let pos = usize::try_from(idx.saturating_sub(1)).unwrap_or(usize::MAX);
            for node in &self.nodes {
                let must_have = node.commit_index >= idx
                    || (node.alive
                        && node.role == RaftRole::Leader
                        && node.current_term >= *expected_term);
                if must_have {
                    let Some(entry) = node.log.get(pos) else {
                        return Err(format!(
                            "committed entry #{idx} missing on N{} (role={:?}, commit={})",
                            node.node_id, node.role, node.commit_index
                        ));
                    };
                    if entry.term != *expected_term || &entry.command != expected_cmd {
                        return Err(format!(
                            "committed entry #{idx} mutated on N{}: expected ({expected_term}, {expected_cmd}), got ({}, {})",
                            node.node_id, entry.term, entry.command
                        ));
                    }
                }
            }
        }

        Ok(())
    }

    /// Computes a deterministic 16-character lowercase hex FNV-1a 64-bit digest of complete cluster state.
    #[must_use]
    pub fn state_digest_hex(&self) -> String {
        let mut h = Fnv1a64::new();
        h.write_u64(self.seed);
        h.write_u32(self.tick_ms);
        h.write_u8(u8::from(self.network.partition_active));
        h.write_bytes(&self.network.partition_groups);
        h.write_u32(self.network.delay_ms);
        h.write_u8(self.network.drop_rate_pct);
        h.write_u64(self.network.packets_sent);
        h.write_u64(self.network.packets_delivered);
        h.write_u64(self.network.packets_dropped_partition);
        h.write_u64(self.network.packets_dropped_fault);
        h.write_u64(self.network.packets_dropped_overflow);
        h.write_u32(self.elections_started);
        h.write_u32(self.leader_changes);
        h.write_u32(self.rollbacks_count);

        for node in &self.nodes {
            h.write_u8(node.node_id);
            h.write_u8(match node.role {
                RaftRole::Follower => 0,
                RaftRole::Candidate => 1,
                RaftRole::Leader => 2,
            });
            h.write_u32(node.current_term);
            h.write_u8(node.voted_for.unwrap_or(0));
            h.write_u8(u8::from(node.alive));
            h.write_u32(node.election_elapsed_ms);
            h.write_u32(node.election_timeout_ms);
            h.write_u32(node.commit_index);
            h.write_u32(node.last_log_index());
            for entry in &node.log {
                h.write_u32(entry.index);
                h.write_u32(entry.term);
                h.write_bytes(entry.command.as_bytes());
                h.write_u8(0);
            }
        }

        h.finish_hex()
    }

    /// Produces a bounded wire-ready snapshot of the entire cluster.
    #[must_use]
    pub fn snapshot(&self) -> RaftStateSnapshot {
        let nodes = self
            .nodes
            .iter()
            .map(|n| n.to_view(self.network.group_of(n.node_id)))
            .collect();
        RaftStateSnapshot {
            seed: self.seed,
            tick_ms: self.tick_ms,
            state_digest_hex: self.state_digest_hex(),
            partition_active: self.network.partition_active,
            delay_ms: self.network.delay_ms,
            drop_rate_pct: self.network.drop_rate_pct,
            alive_count: self.alive_count(),
            quorum_available: self.quorum_available(),
            current_leader: self.current_leader(),
            highest_term: self.highest_term(),
            committed_count: self.committed_count(),
            elections_started: self.elections_started,
            leader_changes: self.leader_changes,
            rollbacks_count: self.rollbacks_count,
            packets_sent: self.network.packets_sent,
            packets_delivered: self.network.packets_delivered,
            packets_dropped_partition: self.network.packets_dropped_partition,
            packets_dropped_fault: self.network.packets_dropped_fault,
            packets_dropped_overflow: self.network.packets_dropped_overflow,
            inflight_count: u16::try_from(self.network.inflight_len()).unwrap_or(u16::MAX),
            nodes,
            inflight_packets: self.network.snapshot_packets(),
            recent_events: self.recent_events.iter().cloned().collect(),
            recorded_faults: self.recorded_faults.iter().cloned().collect(),
        }
    }

    /// Returns total elections started since cluster init/reset.
    #[must_use]
    pub const fn elections_started(&self) -> u32 {
        self.elections_started
    }

    /// Returns total leader changes observed since cluster init/reset.
    #[must_use]
    pub const fn leader_changes(&self) -> u32 {
        self.leader_changes
    }

    /// Returns total conflicting uncommitted log entries truncated during reconciliation.
    #[must_use]
    pub const fn rollbacks_count(&self) -> u32 {
        self.rollbacks_count
    }

    /// Returns recent consensus/fault events recorded on this cluster.
    #[must_use]
    pub fn recent_events(&self) -> &VecDeque<RaftEventRecord> {
        &self.recent_events
    }

    fn kill_node_inner(&mut self, node_id: u8) -> Result<(), ConsensusError> {
        let idx = node_index(node_id)?;
        if let Some(node) = self.nodes.get_mut(idx) {
            node.kill();
        }
        self.push_event(
            Some(node_id),
            RaftEventKind::NodeKilled,
            format!("N{node_id} crashed (volatile state cleared)"),
        );
        Ok(())
    }

    fn record_committed_range(&mut self, node_id: u8, old_commit: u32, new_commit: u32) {
        let idx = usize::from(node_id.saturating_sub(1));
        let newly_committed: Vec<RaftLogEntry> =
            self.nodes.get(idx).map_or_else(Vec::new, |node| {
                let start = usize::try_from(old_commit).unwrap_or(0);
                let end = usize::try_from(new_commit).unwrap_or(0).min(node.log.len());
                node.log
                    .get(start..end)
                    .map_or_else(Vec::new, |s| s.to_vec())
            });

        for entry in newly_committed {
            let is_first_commit = !self.committed_history.contains_key(&entry.index);
            self.committed_history
                .entry(entry.index)
                .or_insert_with(|| (entry.term, entry.command.clone()));
            if is_first_commit {
                self.push_event(
                    Some(node_id),
                    RaftEventKind::EntryCommitted,
                    format!(
                        "quorum committed #{} '{}' (term {})",
                        entry.index, entry.command, entry.term
                    ),
                );
            }
        }
    }

    fn push_event(&mut self, node_id: Option<u8>, kind: RaftEventKind, mut summary: String) {
        if summary.len() > RAFT_MAX_EVENT_SUMMARY_BYTES {
            let mut cut = RAFT_MAX_EVENT_SUMMARY_BYTES;
            while cut > 0 && !summary.is_char_boundary(cut) {
                cut = cut.saturating_sub(1);
            }
            summary.truncate(cut);
        }
        if self.recent_events.len() >= RAFT_RECENT_EVENTS_CAP {
            let _ = self.recent_events.pop_front();
        }
        let seq = self.next_event_seq;
        self.next_event_seq = self.next_event_seq.saturating_add(1);
        self.recent_events.push_back(RaftEventRecord {
            seq,
            at_ms: self.tick_ms,
            term: self.highest_term(),
            node_id,
            kind,
            summary,
        });
    }

    fn record_fault(&mut self, action: &ValidatedRaftAction) {
        if self.recorded_faults.len() >= RAFT_MAX_REPLAY_ACTIONS {
            let _ = self.recorded_faults.pop_front();
        }
        self.recorded_faults.push_back(RaftScheduledFault {
            at_ms: self.tick_ms,
            action: action.to_wire(),
        });
    }
}

fn node_index(node_id: u8) -> Result<usize, ConsensusError> {
    if !(1..=RAFT_NODE_COUNT).contains(&node_id) {
        return Err(ConsensusError::InvalidNode { node_id });
    }
    Ok(usize::from(node_id.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safety_verifier_catches_leader_completeness_double_leader_and_commit_regression() {
        // 1. Leader Completeness violation: leader missing previously committed entry even when commit_index < idx.
        let mut c = RaftCluster::new_warmed(protocol_schema::RAFT_DEFAULT_SEED);
        c.nodes[0].role = RaftRole::Leader;
        c.nodes[0].current_term = 2;
        c.nodes[0].commit_index = 0;
        c.nodes[0].log.clear();
        let err = c
            .verify_safety_invariants()
            .expect_err("must detect leader completeness or commit monotonicity violation");
        assert!(err.contains("commit monotonicity") || err.contains("committed entry"));

        // Fresh leader without commit regression, missing committed entry #2.
        let mut c2 = RaftCluster::new_warmed(protocol_schema::RAFT_DEFAULT_SEED);
        c2.max_commit_index[0] = 0;
        c2.nodes[0].role = RaftRole::Leader;
        c2.nodes[0].current_term = 2;
        c2.nodes[0].commit_index = 0;
        c2.nodes[0].log.truncate(1);
        let err2 = c2
            .verify_safety_invariants()
            .expect_err("must detect leader missing committed entry #2");
        assert!(err2.contains("committed entry #2 missing"));

        // 2. Latched double-leader election safety violation.
        let mut c3 = RaftCluster::new_warmed(protocol_schema::RAFT_DEFAULT_SEED);
        c3.election_safety_violation = Some("simulated double leader".to_owned());
        assert!(c3.verify_safety_invariants().is_err());

        // 3. UTF-8 char-boundary truncation never panics on multi-byte characters.
        let mut c4 = RaftCluster::new_seeded(1);
        let multi = "é".repeat(100); // 200 bytes
        c4.push_event(None, RaftEventKind::ClusterReset, multi);
        let last = c4.recent_events.back().expect("event recorded");
        assert!(last.summary.len() <= RAFT_MAX_EVENT_SUMMARY_BYTES);
    }
}
