//! Deterministic in-memory virtual network router with partition, delay, drop, and cap controls.

use protocol_schema::{
    RAFT_BASE_LINK_LATENCY_MS, RAFT_MAX_DELAY_MS, RAFT_MAX_DROP_RATE_PCT,
    RAFT_MAX_INFLIGHT_PACKETS, RAFT_SNAPSHOT_PACKETS_CAP, RAFT_TICK_MS, RaftPacketView,
};

use crate::node::{OutboundRpc, RaftRpc};
use crate::prng::SplitMix64;

/// A single in-flight RPC travelling across the virtual network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualPacket {
    pub packet_id: u64,
    pub from: u8,
    pub to: u8,
    pub rpc: RaftRpc,
    pub sent_at_ms: u32,
    pub deliver_at_ms: u32,
}

impl VirtualPacket {
    /// Projects this in-flight packet into its wire-safe visual summary.
    #[must_use]
    pub fn to_view(&self) -> RaftPacketView {
        RaftPacketView {
            packet_id: self.packet_id,
            from: self.from,
            to: self.to,
            kind: self.rpc.kind(),
            term: self.rpc.term(),
            sent_at_ms: self.sent_at_ms,
            deliver_at_ms: self.deliver_at_ms,
            entries_count: self.rpc.entries_count(),
            granted_or_ok: self.rpc.granted_or_ok(),
        }
    }
}

/// Deterministic routing outcome when a node attempts to transmit an RPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    Queued { packet_id: u64, deliver_at_ms: u32 },
    DroppedPartition,
    DroppedFault,
    DroppedOverflow,
}

/// Bounded in-memory virtual network router connecting the 5 Raft nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualNetwork {
    pub partition_groups: [u8; 5],
    pub partition_active: bool,
    pub delay_ms: u32,
    pub drop_rate_pct: u8,
    pub next_packet_id: u64,
    pub packets_sent: u64,
    pub packets_delivered: u64,
    pub packets_dropped_partition: u64,
    pub packets_dropped_fault: u64,
    pub packets_dropped_overflow: u64,
    in_flight: Vec<VirtualPacket>,
}

impl VirtualNetwork {
    /// Creates a healthy, unpartitioned virtual network with zero injected faults.
    #[must_use]
    pub fn new() -> Self {
        Self {
            partition_groups: [0; 5],
            partition_active: false,
            delay_ms: 0,
            drop_rate_pct: 0,
            next_packet_id: 1,
            packets_sent: 0,
            packets_delivered: 0,
            packets_dropped_partition: 0,
            packets_dropped_fault: 0,
            packets_dropped_overflow: 0,
            in_flight: Vec::with_capacity(32),
        }
    }

    /// Returns the partition group (`0` = majority/default, `1` = isolated minority) for `node_id` (`1..=5`).
    #[must_use]
    pub fn group_of(&self, node_id: u8) -> u8 {
        let idx = usize::from(node_id.saturating_sub(1));
        self.partition_groups.get(idx).copied().unwrap_or(0)
    }

    /// Configures a deterministic 3-vs-2 partition isolating `minority_a` and `minority_b` in group `1`.
    pub fn apply_partition_3v2(&mut self, minority_a: u8, minority_b: u8) {
        self.partition_groups = [0; 5];
        for id in [minority_a, minority_b] {
            let idx = usize::from(id.saturating_sub(1));
            if let Some(slot) = self.partition_groups.get_mut(idx) {
                *slot = 1;
            }
        }
        self.partition_active = true;
    }

    /// Restores full network connectivity across all 5 nodes.
    pub fn heal(&mut self) {
        self.partition_groups = [0; 5];
        self.partition_active = false;
    }

    /// Updates injected virtual latency (`0..=1,000 ms`) and random packet drop rate (`0..=50%`).
    pub fn set_faults(&mut self, delay_ms: u32, drop_rate_pct: u8) {
        self.delay_ms = delay_ms.min(RAFT_MAX_DELAY_MS);
        self.drop_rate_pct = drop_rate_pct.min(RAFT_MAX_DROP_RATE_PCT);
    }

    /// Routes an outbound RPC through partition, fault-drop, and bounded-queue checks.
    pub fn send(
        &mut self,
        now_ms: u32,
        outbound: OutboundRpc,
        prng: &mut SplitMix64,
    ) -> SendOutcome {
        self.packets_sent = self.packets_sent.saturating_add(1);

        if self.partition_active && self.group_of(outbound.from) != self.group_of(outbound.to) {
            self.packets_dropped_partition = self.packets_dropped_partition.saturating_add(1);
            return SendOutcome::DroppedPartition;
        }

        if self.drop_rate_pct > 0 {
            let roll = (prng.next_u64() % 100) as u8;
            if roll < self.drop_rate_pct {
                self.packets_dropped_fault = self.packets_dropped_fault.saturating_add(1);
                return SendOutcome::DroppedFault;
            }
        }

        if self.in_flight.len() >= RAFT_MAX_INFLIGHT_PACKETS {
            self.packets_dropped_overflow = self.packets_dropped_overflow.saturating_add(1);
            return SendOutcome::DroppedOverflow;
        }

        let jitter_steps = prng.range_inclusive_u32(0, 1);
        let jitter_ms = jitter_steps.saturating_mul(RAFT_TICK_MS);
        let deliver_at_ms = now_ms
            .saturating_add(RAFT_BASE_LINK_LATENCY_MS)
            .saturating_add(self.delay_ms)
            .saturating_add(jitter_ms);

        let packet_id = self.next_packet_id;
        self.next_packet_id = self.next_packet_id.saturating_add(1);

        self.in_flight.push(VirtualPacket {
            packet_id,
            from: outbound.from,
            to: outbound.to,
            rpc: outbound.rpc,
            sent_at_ms: now_ms,
            deliver_at_ms,
        });

        SendOutcome::Queued {
            packet_id,
            deliver_at_ms,
        }
    }

    /// Drains all packets due at or before `now_ms`, dropping any packet now blocked by a newly applied partition.
    pub fn drain_due(&mut self, now_ms: u32) -> Vec<VirtualPacket> {
        let mut due = Vec::new();
        let mut remaining = Vec::with_capacity(self.in_flight.len());
        let partition_active = self.partition_active;
        let groups = self.partition_groups;

        for pkt in self.in_flight.drain(..) {
            if pkt.deliver_at_ms <= now_ms {
                let g_from = groups
                    .get(usize::from(pkt.from.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0);
                let g_to = groups
                    .get(usize::from(pkt.to.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0);
                if partition_active && g_from != g_to {
                    self.packets_dropped_partition =
                        self.packets_dropped_partition.saturating_add(1);
                } else {
                    due.push(pkt);
                }
            } else {
                remaining.push(pkt);
            }
        }
        self.in_flight = remaining;

        due.sort_by_key(|p| (p.deliver_at_ms, p.packet_id));
        self.packets_delivered = self
            .packets_delivered
            .saturating_add(u64::try_from(due.len()).unwrap_or(0));
        due
    }

    /// Number of packets currently buffered in-flight (`0..=256`).
    #[must_use]
    pub fn inflight_len(&self) -> usize {
        self.in_flight.len()
    }

    /// Total dropped packets across partition, fault, and overflow causes.
    #[must_use]
    pub const fn total_dropped(&self) -> u64 {
        self.packets_dropped_partition
            .saturating_add(self.packets_dropped_fault)
            .saturating_add(self.packets_dropped_overflow)
    }

    /// Returns up to `RAFT_SNAPSHOT_PACKETS_CAP` (`32`) sorted in-flight packet views for UI rendering.
    #[must_use]
    pub fn snapshot_packets(&self) -> Vec<RaftPacketView> {
        let mut ordered: Vec<&VirtualPacket> = self.in_flight.iter().collect();
        ordered.sort_by_key(|p| (p.deliver_at_ms, p.packet_id));
        ordered
            .into_iter()
            .take(RAFT_SNAPSHOT_PACKETS_CAP)
            .map(VirtualPacket::to_view)
            .collect()
    }
}

impl Default for VirtualNetwork {
    fn default() -> Self {
        Self::new()
    }
}
