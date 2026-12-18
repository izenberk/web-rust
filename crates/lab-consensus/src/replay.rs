//! Isolated deterministic seed replay engine and named chaos scenario presets.

use std::time::Instant;

use protocol_schema::{
    MAX_SAFE_JS_INT, RAFT_MAX_REPLAY_EVENTS, RAFT_TICK_MS, RaftEventRecord, RaftReplayOutcome,
    RaftScenarioPreset, ValidatedRaftAction, ValidatedRaftReplay,
};

use crate::cluster::RaftCluster;

/// A validated virtual-time fault trigger used inside an isolated deterministic replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayStep {
    pub at_ms: u32,
    pub action: ValidatedRaftAction,
}

/// Builds the deterministic fault schedule for a built-in named scenario preset.
#[must_use]
pub fn build_preset_schedule(preset: RaftScenarioPreset, horizon_ms: u32) -> Vec<ReplayStep> {
    let raw: Vec<ReplayStep> = match preset {
        RaftScenarioPreset::LeaderFailover => vec![
            ReplayStep {
                at_ms: 450,
                action: ValidatedRaftAction::Propose {
                    command: "tx:init=100".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 700,
                action: ValidatedRaftAction::KillLeader,
            },
            ReplayStep {
                at_ms: 1_500,
                action: ValidatedRaftAction::Propose {
                    command: "tx:failover=200".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 2_100,
                action: ValidatedRaftAction::RestartAll,
            },
        ],
        RaftScenarioPreset::SplitBrainRollback => vec![
            ReplayStep {
                at_ms: 450,
                action: ValidatedRaftAction::Propose {
                    command: "base:v1".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 700,
                action: ValidatedRaftAction::Partition3v2,
            },
            // Fires 30 ms after split before the 3-node majority times out: lands on the isolated old minority leader.
            ReplayStep {
                at_ms: 730,
                action: ValidatedRaftAction::Propose {
                    command: "minor:stale".to_owned(),
                    target_node: None,
                },
            },
            // Fires after the 3-node majority elects a higher-term leader.
            ReplayStep {
                at_ms: 1_500,
                action: ValidatedRaftAction::Propose {
                    command: "major:commit".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 1_900,
                action: ValidatedRaftAction::HealNetwork,
            },
        ],
        RaftScenarioPreset::FlakyNetwork => vec![
            ReplayStep {
                at_ms: 450,
                action: ValidatedRaftAction::SetNetworkFaults {
                    delay_ms: 120,
                    drop_rate_pct: 30,
                },
            },
            ReplayStep {
                at_ms: 600,
                action: ValidatedRaftAction::Propose {
                    command: "net:flaky-1".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 1_300,
                action: ValidatedRaftAction::Propose {
                    command: "net:flaky-2".to_owned(),
                    target_node: None,
                },
            },
            ReplayStep {
                at_ms: 2_000,
                action: ValidatedRaftAction::SetNetworkFaults {
                    delay_ms: 0,
                    drop_rate_pct: 0,
                },
            },
            ReplayStep {
                at_ms: 2_300,
                action: ValidatedRaftAction::Propose {
                    command: "net:healed-3".to_owned(),
                    target_node: None,
                },
            },
        ],
        RaftScenarioPreset::CustomSchedule => Vec::new(),
    };

    raw.into_iter()
        .filter(|step| step.at_ms <= horizon_ms)
        .collect()
}

/// Executes a completely isolated, non-destructive deterministic Raft simulation from tick `0`.
///
/// Guarantees bit-exact identical `state_digest_hex`, `final_nodes`, and `trace` across repeated
/// invocations with identical inputs while verifying all Raft safety invariants on every tick.
#[must_use]
pub fn run_deterministic_replay(req: &ValidatedRaftReplay) -> RaftReplayOutcome {
    let started = Instant::now();
    let mut cluster = RaftCluster::new_seeded(req.seed());

    let mut steps: Vec<(u32, usize, ValidatedRaftAction)> = match req.preset() {
        RaftScenarioPreset::CustomSchedule => req
            .schedule()
            .iter()
            .enumerate()
            .map(|(i, f)| (quantize_tick(f.at_ms()), i, f.action().clone()))
            .collect(),
        preset => build_preset_schedule(preset, req.horizon_ms())
            .into_iter()
            .enumerate()
            .map(|(i, s)| (quantize_tick(s.at_ms), i, s.action))
            .collect(),
    };
    steps.sort_by_key(|(at_ms, idx, _)| (*at_ms, *idx));

    let mut next_step_idx: usize = 0;
    let mut safety_verified = true;
    let mut trace: Vec<RaftEventRecord> = Vec::with_capacity(RAFT_MAX_REPLAY_EVENTS);
    let mut last_captured_seq: u64 = 0;

    // Apply any tick-0 faults before the first step.
    apply_due_steps(&mut cluster, &steps, &mut next_step_idx);
    capture_new_events(&cluster, &mut trace, &mut last_captured_seq);
    if cluster.verify_safety_invariants().is_err() {
        safety_verified = false;
    }

    let total_ticks = req.horizon_ms() / RAFT_TICK_MS;
    for _ in 0..total_ticks {
        cluster.step_tick();
        apply_due_steps(&mut cluster, &steps, &mut next_step_idx);
        capture_new_events(&cluster, &mut trace, &mut last_captured_seq);
        if safety_verified && cluster.verify_safety_invariants().is_err() {
            safety_verified = false;
        }
    }

    let elapsed_us = started
        .elapsed()
        .as_micros()
        .min(u128::from(MAX_SAFE_JS_INT)) as u64;
    let snap = cluster.snapshot();

    RaftReplayOutcome {
        seed: req.seed(),
        preset: req.preset(),
        horizon_ms: req.horizon_ms(),
        elapsed_us,
        state_digest_hex: snap.state_digest_hex,
        final_term: snap.highest_term,
        final_leader: snap.current_leader,
        committed_count: snap.committed_count,
        elections_started: snap.elections_started,
        leader_changes: snap.leader_changes,
        rollbacks_count: snap.rollbacks_count,
        packets_sent: snap.packets_sent,
        packets_delivered: snap.packets_delivered,
        packets_dropped: cluster.network().total_dropped(),
        safety_verified,
        final_nodes: snap.nodes,
        trace,
    }
}

const fn quantize_tick(ms: u32) -> u32 {
    (ms / RAFT_TICK_MS).saturating_mul(RAFT_TICK_MS)
}

fn apply_due_steps(
    cluster: &mut RaftCluster,
    steps: &[(u32, usize, ValidatedRaftAction)],
    cursor: &mut usize,
) {
    while let Some((at_ms, _, action)) = steps.get(*cursor) {
        if *at_ms > cluster.tick_ms() {
            break;
        }
        // Best-effort inside a replay schedule (e.g. if a proposal lands during an active election).
        let _ = cluster.apply_action(action);
        *cursor = cursor.saturating_add(1);
    }
}

fn capture_new_events(cluster: &RaftCluster, out: &mut Vec<RaftEventRecord>, last_seq: &mut u64) {
    for ev in cluster.recent_events() {
        if ev.seq > *last_seq {
            *last_seq = ev.seq;
            if out.len() < RAFT_MAX_REPLAY_EVENTS {
                out.push(ev.clone());
            }
        }
    }
}
