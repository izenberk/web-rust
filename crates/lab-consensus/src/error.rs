//! Typed error taxonomy for `crates/lab-consensus`.

use thiserror::Error;

/// Domain errors returned by the Raft consensus simulator.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ConsensusError {
    /// No alive node currently holds the `Leader` role (or the explicitly targeted node is not an alive leader).
    #[error("no active leader available to accept proposal or leadership action")]
    NoLeader,

    /// The leader's bounded in-memory log (`64` entries) is full until the cluster is reset.
    #[error("raft node log capacity ({cap} entries) reached; reset cluster to continue")]
    LogFull { cap: usize },

    /// Node identifier fell outside the fixed 5-node topology (`1..=5`).
    #[error("invalid raft node id {node_id}; expected 1..=5")]
    InvalidNode { node_id: u8 },

    /// Deterministic replay schedule violated horizon or action constraints.
    #[error("invalid replay schedule: {detail}")]
    InvalidSchedule { detail: &'static str },
}
