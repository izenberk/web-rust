//! Consensus & Chaos in a Box (`crates/lab-consensus`, Module 04).
//!
//! Pure-Rust, zero-`unsafe`, panic-denied deterministic 5-node Raft consensus simulator:
//! - Independent `Follower` / `Candidate` / `Leader` state machines (`Node 1..=5`, quorum `3`)
//! - Discrete `10 ms` virtual-time clock with seeded SplitMix64 PRNG (zero wall-clock jitter)
//! - In-memory virtual network router supporting 3-vs-2 partitions, delay, packet drops, and cap enforcement
//! - Figure 2 Raft safety: Election Safety, Log Matching, Leader Completeness, and minority rollback on heal
//! - Isolated deterministic seed replay engine with built-in chaos scenarios and FNV-1a 64-bit state digest

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod cluster;
pub mod error;
pub mod network;
pub mod node;
pub mod prng;
pub mod replay;

pub use cluster::RaftCluster;
pub use error::ConsensusError;
pub use network::{SendOutcome, VirtualNetwork, VirtualPacket};
pub use node::{NodeState, OutboundRpc, RaftRpc};
pub use prng::{Fnv1a64, SplitMix64};
pub use replay::{build_preset_schedule, run_deterministic_replay};
