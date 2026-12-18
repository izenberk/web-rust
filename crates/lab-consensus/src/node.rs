//! Pure deterministic Raft node state machine (Ongaro & Ousterhout Figure 2).

use protocol_schema::{
    RAFT_HEARTBEAT_INTERVAL_MS, RAFT_MAX_ELECTION_TIMEOUT_MS, RAFT_MAX_LOG_ENTRIES,
    RAFT_MIN_ELECTION_TIMEOUT_MS, RAFT_NODE_COUNT, RAFT_QUORUM_SIZE, RAFT_TICK_MS, RaftLogEntry,
    RaftNodeView, RaftRole, RaftRpcKind,
};

use crate::error::ConsensusError;
use crate::prng::SplitMix64;

/// Virtual RPC payload exchanged between simulated Raft nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaftRpc {
    RequestVote {
        term: u32,
        candidate_id: u8,
        last_log_index: u32,
        last_log_term: u32,
    },
    RequestVoteReply {
        term: u32,
        vote_granted: bool,
    },
    AppendEntries {
        term: u32,
        leader_id: u8,
        prev_log_index: u32,
        prev_log_term: u32,
        entries: Vec<RaftLogEntry>,
        leader_commit: u32,
    },
    AppendEntriesReply {
        term: u32,
        success: bool,
        match_index: u32,
        conflict_index: u32,
    },
}

impl RaftRpc {
    /// Wire-visible RPC category for HUD and topology rendering.
    #[must_use]
    pub const fn kind(&self) -> RaftRpcKind {
        match self {
            Self::RequestVote { .. } => RaftRpcKind::RequestVote,
            Self::RequestVoteReply { .. } => RaftRpcKind::RequestVoteReply,
            Self::AppendEntries { .. } => RaftRpcKind::AppendEntries,
            Self::AppendEntriesReply { .. } => RaftRpcKind::AppendEntriesReply,
        }
    }

    /// Term carried in this RPC.
    #[must_use]
    pub const fn term(&self) -> u32 {
        match self {
            Self::RequestVote { term, .. }
            | Self::RequestVoteReply { term, .. }
            | Self::AppendEntries { term, .. }
            | Self::AppendEntriesReply { term, .. } => *term,
        }
    }

    /// Number of replicated entries carried (non-zero only for `AppendEntries`).
    #[must_use]
    pub fn entries_count(&self) -> u8 {
        match self {
            Self::AppendEntries { entries, .. } => u8::try_from(entries.len()).unwrap_or(u8::MAX),
            _ => 0,
        }
    }

    /// Boolean reply status for `RequestVoteReply` / `AppendEntriesReply`.
    #[must_use]
    pub const fn granted_or_ok(&self) -> Option<bool> {
        match self {
            Self::RequestVoteReply { vote_granted, .. } => Some(*vote_granted),
            Self::AppendEntriesReply { success, .. } => Some(*success),
            Self::RequestVote { .. } | Self::AppendEntries { .. } => None,
        }
    }
}

/// Directed virtual RPC emitted by a node during a tick or message handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundRpc {
    pub from: u8,
    pub to: u8,
    pub rpc: RaftRpc,
}

/// Observable side effect returned when processing a single incoming RPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RpcEffect {
    pub became_leader: bool,
    pub rolled_back_entries: u32,
    pub commit_advanced: Option<(u32, u32)>,
}

/// Observable side effect returned when advancing a node's logical timer by one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickEffect {
    None,
    ElectionStarted { new_term: u32 },
}

/// Complete state for one node (`node_id` in `1..=5`) in the simulated Raft cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeState {
    pub node_id: u8,
    pub role: RaftRole,
    pub current_term: u32,
    pub voted_for: Option<u8>,
    pub leader_id: Option<u8>,
    pub alive: bool,
    pub election_elapsed_ms: u32,
    pub election_timeout_ms: u32,
    pub heartbeat_elapsed_ms: u32,
    pub votes_granted: u8,
    pub log: Vec<RaftLogEntry>,
    pub commit_index: u32,
    pub next_index: [u32; 5],
    pub match_index: [u32; 5],
}

impl NodeState {
    /// Initializes a healthy `Follower` node with a deterministically seeded election timeout.
    #[must_use]
    pub fn new(node_id: u8, prng: &mut SplitMix64) -> Self {
        let timeout = draw_election_timeout_ms(prng);
        Self {
            node_id,
            role: RaftRole::Follower,
            current_term: 0,
            voted_for: None,
            leader_id: None,
            alive: true,
            election_elapsed_ms: 0,
            election_timeout_ms: timeout,
            heartbeat_elapsed_ms: 0,
            votes_granted: 0,
            log: Vec::with_capacity(16),
            commit_index: 0,
            next_index: [1; 5],
            match_index: [0; 5],
        }
    }

    /// 1-based index of the last entry in this node's log (`0` if empty).
    #[must_use]
    pub fn last_log_index(&self) -> u32 {
        u32::try_from(self.log.len()).unwrap_or(u32::MAX)
    }

    /// Term of the last entry in this node's log (`0` if empty).
    #[must_use]
    pub fn last_log_term(&self) -> u32 {
        self.log.last().map_or(0, |e| e.term)
    }

    /// Term at 1-based `index` (`0` for index `0` or out-of-range).
    #[must_use]
    pub fn term_at(&self, index: u32) -> u32 {
        if index == 0 {
            return 0;
        }
        let pos = usize::try_from(index.saturating_sub(1)).unwrap_or(usize::MAX);
        self.log.get(pos).map_or(0, |e| e.term)
    }

    /// Advances this node's election or heartbeat timer by one `RAFT_TICK_MS` step.
    pub fn step_timer(&mut self, prng: &mut SplitMix64, out: &mut Vec<OutboundRpc>) -> TickEffect {
        if !self.alive {
            return TickEffect::None;
        }

        match self.role {
            RaftRole::Leader => {
                self.heartbeat_elapsed_ms = self.heartbeat_elapsed_ms.saturating_add(RAFT_TICK_MS);
                if self.heartbeat_elapsed_ms >= RAFT_HEARTBEAT_INTERVAL_MS {
                    self.heartbeat_elapsed_ms = 0;
                    self.broadcast_append_entries(out);
                }
                TickEffect::None
            }
            RaftRole::Follower | RaftRole::Candidate => {
                self.election_elapsed_ms = self.election_elapsed_ms.saturating_add(RAFT_TICK_MS);
                if self.election_elapsed_ms >= self.election_timeout_ms {
                    self.start_election(prng, out);
                    TickEffect::ElectionStarted {
                        new_term: self.current_term,
                    }
                } else {
                    TickEffect::None
                }
            }
        }
    }

    /// Processes a single delivered virtual RPC according to Raft Figure 2 safety rules.
    pub fn handle_rpc(
        &mut self,
        from: u8,
        rpc: RaftRpc,
        prng: &mut SplitMix64,
        out: &mut Vec<OutboundRpc>,
    ) -> RpcEffect {
        if !self.alive {
            return RpcEffect::default();
        }

        let rpc_term = rpc.term();
        if rpc_term > self.current_term {
            self.step_down_to_follower(rpc_term);
        }

        match rpc {
            RaftRpc::RequestVote {
                term,
                candidate_id,
                last_log_index,
                last_log_term,
            } => {
                self.handle_request_vote(
                    from,
                    term,
                    candidate_id,
                    last_log_index,
                    last_log_term,
                    prng,
                    out,
                );
                RpcEffect::default()
            }
            RaftRpc::RequestVoteReply { term, vote_granted } => {
                self.handle_request_vote_reply(from, term, vote_granted, out)
            }
            RaftRpc::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
            } => self.handle_append_entries(
                from,
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                out,
            ),
            RaftRpc::AppendEntriesReply {
                term,
                success,
                match_index,
                conflict_index,
            } => self.handle_append_entries_reply(
                from,
                term,
                success,
                match_index,
                conflict_index,
                out,
            ),
        }
    }

    /// Appends a new client command to this node's log if it is an alive `Leader` with capacity.
    pub fn propose(
        &mut self,
        command: String,
        out: &mut Vec<OutboundRpc>,
    ) -> Result<u32, ConsensusError> {
        if !self.alive || self.role != RaftRole::Leader {
            return Err(ConsensusError::NoLeader);
        }
        if self.log.len() >= RAFT_MAX_LOG_ENTRIES {
            return Err(ConsensusError::LogFull {
                cap: RAFT_MAX_LOG_ENTRIES,
            });
        }
        let next_idx = self.last_log_index().saturating_add(1);
        self.log.push(RaftLogEntry {
            index: next_idx,
            term: self.current_term,
            command,
        });
        let self_slot = usize::from(self.node_id.saturating_sub(1));
        if let Some(m) = self.match_index.get_mut(self_slot) {
            *m = next_idx;
        }
        if let Some(n) = self.next_index.get_mut(self_slot) {
            *n = next_idx.saturating_add(1);
        }
        self.heartbeat_elapsed_ms = 0;
        self.broadcast_append_entries(out);
        Ok(next_idx)
    }

    /// Crashes this node, dropping volatile state while preserving Raft durable fields (`term`, `voted_for`, `log`, `commit_index`).
    pub fn kill(&mut self) {
        self.alive = false;
        self.role = RaftRole::Follower;
        self.leader_id = None;
        self.votes_granted = 0;
        self.election_elapsed_ms = 0;
        self.heartbeat_elapsed_ms = 0;
    }

    /// Restarts a crashed node as a `Follower` with a freshly seeded election timeout.
    pub fn restart(&mut self, prng: &mut SplitMix64) {
        self.alive = true;
        self.role = RaftRole::Follower;
        self.leader_id = None;
        self.votes_granted = 0;
        self.election_elapsed_ms = 0;
        self.heartbeat_elapsed_ms = 0;
        self.election_timeout_ms = draw_election_timeout_ms(prng);
    }

    /// Projects this node into its serializable protocol view.
    #[must_use]
    pub fn to_view(&self, partition_group: u8) -> RaftNodeView {
        RaftNodeView {
            node_id: self.node_id,
            role: self.role,
            term: self.current_term,
            voted_for: self.voted_for,
            leader_id: self.leader_id,
            alive: self.alive,
            partition_group,
            election_elapsed_ms: self.election_elapsed_ms,
            election_timeout_ms: self.election_timeout_ms,
            commit_index: self.commit_index,
            last_log_index: self.last_log_index(),
            last_log_term: self.last_log_term(),
            log: self.log.clone(),
        }
    }

    fn step_down_to_follower(&mut self, new_term: u32) {
        self.current_term = new_term;
        self.role = RaftRole::Follower;
        self.voted_for = None;
        self.leader_id = None;
        self.votes_granted = 0;
        self.heartbeat_elapsed_ms = 0;
    }

    fn start_election(&mut self, prng: &mut SplitMix64, out: &mut Vec<OutboundRpc>) {
        self.current_term = self.current_term.saturating_add(1);
        self.role = RaftRole::Candidate;
        self.voted_for = Some(self.node_id);
        self.leader_id = None;
        self.election_elapsed_ms = 0;
        self.election_timeout_ms = draw_election_timeout_ms(prng);
        self.votes_granted = node_bit(self.node_id);

        let last_log_index = self.last_log_index();
        let last_log_term = self.last_log_term();
        for peer in 1..=RAFT_NODE_COUNT {
            if peer == self.node_id {
                continue;
            }
            out.push(OutboundRpc {
                from: self.node_id,
                to: peer,
                rpc: RaftRpc::RequestVote {
                    term: self.current_term,
                    candidate_id: self.node_id,
                    last_log_index,
                    last_log_term,
                },
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_request_vote(
        &mut self,
        from: u8,
        term: u32,
        candidate_id: u8,
        last_log_index: u32,
        last_log_term: u32,
        prng: &mut SplitMix64,
        out: &mut Vec<OutboundRpc>,
    ) {
        let can_vote = term >= self.current_term
            && (self.voted_for.is_none() || self.voted_for == Some(candidate_id))
            && is_log_up_to_date(
                last_log_term,
                last_log_index,
                self.last_log_term(),
                self.last_log_index(),
            );

        if can_vote {
            self.voted_for = Some(candidate_id);
            self.election_elapsed_ms = 0;
            self.election_timeout_ms = draw_election_timeout_ms(prng);
        }

        out.push(OutboundRpc {
            from: self.node_id,
            to: from,
            rpc: RaftRpc::RequestVoteReply {
                term: self.current_term,
                vote_granted: can_vote,
            },
        });
    }

    fn handle_request_vote_reply(
        &mut self,
        from: u8,
        term: u32,
        vote_granted: bool,
        out: &mut Vec<OutboundRpc>,
    ) -> RpcEffect {
        if self.role != RaftRole::Candidate || term != self.current_term || !vote_granted {
            return RpcEffect::default();
        }
        self.votes_granted |= node_bit(from);
        if self.votes_granted.count_ones() >= u32::from(RAFT_QUORUM_SIZE) {
            self.role = RaftRole::Leader;
            self.leader_id = Some(self.node_id);
            self.heartbeat_elapsed_ms = 0;
            self.election_elapsed_ms = 0;
            let last_idx = self.last_log_index();
            let next_idx = last_idx.saturating_add(1);
            self.next_index = [next_idx; 5];
            self.match_index = [0; 5];
            let self_slot = usize::from(self.node_id.saturating_sub(1));
            if let Some(m) = self.match_index.get_mut(self_slot) {
                *m = last_idx;
            }
            self.broadcast_append_entries(out);
            return RpcEffect {
                became_leader: true,
                ..RpcEffect::default()
            };
        }
        RpcEffect::default()
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_append_entries(
        &mut self,
        from: u8,
        term: u32,
        leader_id: u8,
        prev_log_index: u32,
        prev_log_term: u32,
        entries: Vec<RaftLogEntry>,
        leader_commit: u32,
        out: &mut Vec<OutboundRpc>,
    ) -> RpcEffect {
        if term < self.current_term {
            out.push(OutboundRpc {
                from: self.node_id,
                to: from,
                rpc: RaftRpc::AppendEntriesReply {
                    term: self.current_term,
                    success: false,
                    match_index: 0,
                    conflict_index: 1,
                },
            });
            return RpcEffect::default();
        }

        // Valid current-term leader recognized.
        if self.role == RaftRole::Candidate {
            self.role = RaftRole::Follower;
            self.votes_granted = 0;
        }
        self.leader_id = Some(leader_id);
        self.election_elapsed_ms = 0;

        // Consistency check at prev_log_index.
        if prev_log_index > 0 {
            let my_len = self.last_log_index();
            if prev_log_index > my_len {
                out.push(OutboundRpc {
                    from: self.node_id,
                    to: from,
                    rpc: RaftRpc::AppendEntriesReply {
                        term: self.current_term,
                        success: false,
                        match_index: 0,
                        conflict_index: my_len.saturating_add(1),
                    },
                });
                return RpcEffect::default();
            }
            let local_term = self.term_at(prev_log_index);
            if local_term != prev_log_term {
                // Fast backtracking: jump to first entry of the conflicting term.
                let mut conflict_idx = prev_log_index;
                while conflict_idx > 1 && self.term_at(conflict_idx.saturating_sub(1)) == local_term
                {
                    conflict_idx = conflict_idx.saturating_sub(1);
                }
                out.push(OutboundRpc {
                    from: self.node_id,
                    to: from,
                    rpc: RaftRpc::AppendEntriesReply {
                        term: self.current_term,
                        success: false,
                        match_index: 0,
                        conflict_index: conflict_idx.max(1),
                    },
                });
                return RpcEffect::default();
            }
        }

        let mut effect = RpcEffect::default();
        let entries_len = u32::try_from(entries.len()).unwrap_or(u32::MAX);

        for (offset, entry) in entries.into_iter().enumerate() {
            let entry_idx = prev_log_index
                .saturating_add(1)
                .saturating_add(u32::try_from(offset).unwrap_or(u32::MAX));
            let pos = usize::try_from(entry_idx.saturating_sub(1)).unwrap_or(usize::MAX);
            if let Some(existing) = self.log.get(pos) {
                if existing.term != entry.term {
                    // Figure 2 Step 3: truncate conflicting uncommitted suffix before appending.
                    let safe_trunc = pos.max(usize::try_from(self.commit_index).unwrap_or(0));
                    if safe_trunc < self.log.len() {
                        let removed = u32::try_from(self.log.len().saturating_sub(safe_trunc))
                            .unwrap_or(u32::MAX);
                        effect.rolled_back_entries =
                            effect.rolled_back_entries.saturating_add(removed);
                        self.log.truncate(safe_trunc);
                    }
                    if self.log.len() < RAFT_MAX_LOG_ENTRIES && self.log.len() == pos {
                        self.log.push(RaftLogEntry {
                            index: entry_idx,
                            term: entry.term,
                            command: entry.command,
                        });
                    }
                }
            } else if self.log.len() == pos && self.log.len() < RAFT_MAX_LOG_ENTRIES {
                self.log.push(RaftLogEntry {
                    index: entry_idx,
                    term: entry.term,
                    command: entry.command,
                });
            }
        }

        let matched = prev_log_index
            .saturating_add(entries_len)
            .min(self.last_log_index());
        // Figure 2 AppendEntries Step 5: min(leaderCommit, index of last new entry).
        if leader_commit > self.commit_index {
            let new_commit = leader_commit.min(matched);
            if new_commit > self.commit_index {
                let old_commit = self.commit_index;
                self.commit_index = new_commit;
                effect.commit_advanced = Some((old_commit, new_commit));
            }
        }

        out.push(OutboundRpc {
            from: self.node_id,
            to: from,
            rpc: RaftRpc::AppendEntriesReply {
                term: self.current_term,
                success: true,
                match_index: matched,
                conflict_index: 0,
            },
        });
        effect
    }

    fn handle_append_entries_reply(
        &mut self,
        from: u8,
        term: u32,
        success: bool,
        match_index: u32,
        conflict_index: u32,
        out: &mut Vec<OutboundRpc>,
    ) -> RpcEffect {
        if self.role != RaftRole::Leader || term != self.current_term {
            return RpcEffect::default();
        }
        let peer_slot = usize::from(from.saturating_sub(1));
        if success {
            if let Some(m) = self.match_index.get_mut(peer_slot)
                && match_index > *m
            {
                *m = match_index;
            }
            let updated_match = self.match_index.get(peer_slot).copied().unwrap_or(0);
            if let Some(n) = self.next_index.get_mut(peer_slot) {
                *n = updated_match.saturating_add(1).max(1);
            }

            // Figure 2 Leader Commit Rule: only commit an index N > commit_index whose
            // term equals current_term and is replicated on a strict majority (>= 3 of 5).
            let last_idx = self.last_log_index();
            let mut target_commit = self.commit_index;
            for candidate_n in ((self.commit_index.saturating_add(1))..=last_idx).rev() {
                if self.term_at(candidate_n) != self.current_term {
                    continue;
                }
                let mut replicated: u8 = 0;
                for &m in &self.match_index {
                    if m >= candidate_n {
                        replicated = replicated.saturating_add(1);
                    }
                }
                if replicated >= RAFT_QUORUM_SIZE {
                    target_commit = candidate_n;
                    break;
                }
            }
            if target_commit > self.commit_index {
                let old_commit = self.commit_index;
                self.commit_index = target_commit;
                return RpcEffect {
                    commit_advanced: Some((old_commit, target_commit)),
                    ..RpcEffect::default()
                };
            }
        } else {
            let matched = self.match_index.get(peer_slot).copied().unwrap_or(0);
            let floor = matched.saturating_add(1);
            let current_next = self.next_index.get(peer_slot).copied().unwrap_or(1);
            // Ignore stale/reordered rejections that fall at or below already-confirmed match_index
            // or cannot reduce next_index below its current floor.
            if conflict_index < floor || current_next <= floor {
                return RpcEffect::default();
            }
            let reduced = conflict_index
                .clamp(floor, current_next.saturating_sub(1).max(floor))
                .min(self.last_log_index().saturating_add(1));
            if reduced < current_next {
                if let Some(n) = self.next_index.get_mut(peer_slot) {
                    *n = reduced;
                }
                // Retry log reconciliation only when next_index strictly decreased.
                self.send_append_entries_to(from, out);
            }
        }

        RpcEffect::default()
    }

    fn broadcast_append_entries(&self, out: &mut Vec<OutboundRpc>) {
        for peer in 1..=RAFT_NODE_COUNT {
            if peer == self.node_id {
                continue;
            }
            self.send_append_entries_to(peer, out);
        }
    }

    fn send_append_entries_to(&self, peer: u8, out: &mut Vec<OutboundRpc>) {
        let peer_slot = usize::from(peer.saturating_sub(1));
        let next_idx = self.next_index.get(peer_slot).copied().unwrap_or(1).max(1);
        let prev_log_index = next_idx.saturating_sub(1);
        let prev_log_term = self.term_at(prev_log_index);
        let start_pos = usize::try_from(prev_log_index).unwrap_or(usize::MAX);
        let entries = self
            .log
            .get(start_pos..)
            .map_or_else(Vec::new, |s| s.to_vec());

        out.push(OutboundRpc {
            from: self.node_id,
            to: peer,
            rpc: RaftRpc::AppendEntries {
                term: self.current_term,
                leader_id: self.node_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit: self.commit_index,
            },
        });
    }
}

/// Draws a deterministic election timeout in `150..=300 ms` quantized to `RAFT_TICK_MS` (`10 ms`).
fn draw_election_timeout_ms(prng: &mut SplitMix64) -> u32 {
    let min_steps = RAFT_MIN_ELECTION_TIMEOUT_MS / RAFT_TICK_MS;
    let max_steps = RAFT_MAX_ELECTION_TIMEOUT_MS / RAFT_TICK_MS;
    prng.range_inclusive_u32(min_steps, max_steps)
        .saturating_mul(RAFT_TICK_MS)
}

const fn is_log_up_to_date(
    candidate_last_term: u32,
    candidate_last_index: u32,
    my_last_term: u32,
    my_last_index: u32,
) -> bool {
    candidate_last_term > my_last_term
        || (candidate_last_term == my_last_term && candidate_last_index >= my_last_index)
}

const fn node_bit(node_id: u8) -> u8 {
    let shift = node_id.saturating_sub(1);
    if shift < 8 { 1u8 << shift } else { 0 }
}
