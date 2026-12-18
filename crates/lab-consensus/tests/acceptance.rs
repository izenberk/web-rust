//! Acceptance & safety-invariant fuzz tests for `crates/lab-consensus` (Spec 22 Oracles 1–7).

use lab_consensus::{
    ConsensusError, NodeState, OutboundRpc, RaftCluster, RaftRpc, SendOutcome, SplitMix64,
    VirtualNetwork, run_deterministic_replay,
};
use protocol_schema::{
    RAFT_DEFAULT_SEED, RAFT_MAX_INFLIGHT_PACKETS, RAFT_MAX_LOG_ENTRIES, RaftChaosAction,
    RaftLogEntry, RaftReplayRequest, RaftRole, RaftScenarioPreset, RaftScheduledFault,
    ValidatedRaftAction, ValidatedRaftReplay,
};

fn validated_replay(
    seed: u64,
    preset: RaftScenarioPreset,
    horizon_ms: u32,
    schedule: Vec<RaftScheduledFault>,
) -> ValidatedRaftReplay {
    ValidatedRaftReplay::try_from(RaftReplayRequest {
        seed,
        preset,
        horizon_ms,
        schedule,
    })
    .expect("valid replay request")
}

#[test]
fn oracle_1_bit_exact_determinism_and_seed_divergence() {
    let req_a = validated_replay(
        RAFT_DEFAULT_SEED,
        RaftScenarioPreset::SplitBrainRollback,
        3_000,
        vec![],
    );
    let out_1 = run_deterministic_replay(&req_a);
    let out_2 = run_deterministic_replay(&req_a);

    assert!(out_1.safety_verified);
    assert_eq!(out_1.state_digest_hex, out_2.state_digest_hex);
    assert_eq!(out_1.final_nodes, out_2.final_nodes);
    assert_eq!(out_1.trace, out_2.trace);
    assert_eq!(out_1.packets_sent, out_2.packets_sent);
    assert_eq!(out_1.packets_delivered, out_2.packets_delivered);
    assert_eq!(out_1.packets_dropped, out_2.packets_dropped);
    assert_eq!(out_1.rollbacks_count, out_2.rollbacks_count);

    let req_b = validated_replay(
        RAFT_DEFAULT_SEED + 999,
        RaftScenarioPreset::SplitBrainRollback,
        3_000,
        vec![],
    );
    let out_b = run_deterministic_replay(&req_b);
    assert!(out_b.safety_verified);
    assert_ne!(
        out_1.state_digest_hex, out_b.state_digest_hex,
        "distinct seeds must produce distinct deterministic state digests"
    );
}

#[test]
fn oracle_2_leader_election_and_heartbeat_stability() {
    let mut cluster = RaftCluster::new_seeded(RAFT_DEFAULT_SEED);
    cluster.advance_ms(500);

    let leader = cluster
        .current_leader()
        .expect("leader elected within 500 ms virtual");
    let term_after_election = cluster.highest_term();
    let elections_before = cluster.elections_started();
    assert!(term_after_election >= 1);
    cluster
        .verify_safety_invariants()
        .expect("safety invariants hold after election");

    // Advance 2,000 ms under healthy network: zero spurious re-elections!
    cluster.advance_ms(2_000);
    assert_eq!(cluster.current_leader(), Some(leader));
    assert_eq!(cluster.highest_term(), term_after_election);
    assert_eq!(cluster.elections_started(), elections_before);
    cluster
        .verify_safety_invariants()
        .expect("safety invariants hold across steady heartbeats");
}

#[test]
fn oracle_3_kill_leader_failover_preserves_committed_log() {
    let mut cluster = RaftCluster::new_seeded(RAFT_DEFAULT_SEED);
    cluster.advance_ms(450);

    let old_leader = cluster.current_leader().expect("initial leader");
    let old_term = cluster.highest_term();

    cluster
        .apply_action(&ValidatedRaftAction::Propose {
            command: "before:crash".to_owned(),
            target_node: None,
        })
        .expect("proposal accepted");
    cluster.advance_ms(200);
    assert_eq!(cluster.committed_count(), 1);

    cluster
        .apply_action(&ValidatedRaftAction::KillLeader)
        .expect("kill leader succeeds");
    assert_eq!(cluster.alive_count(), 4);

    cluster.advance_ms(800);
    let new_leader = cluster
        .current_leader()
        .expect("remaining 4 nodes must elect a new leader");
    assert_ne!(new_leader, old_leader);
    assert!(cluster.highest_term() > old_term);

    // Propose another command on the new leader and verify both entries commit.
    cluster
        .apply_action(&ValidatedRaftAction::Propose {
            command: "after:failover".to_owned(),
            target_node: None,
        })
        .expect("proposal accepted by new leader");
    cluster.advance_ms(200);
    assert_eq!(cluster.committed_count(), 2);

    // Restart old leader and ensure it catches up cleanly.
    cluster
        .apply_action(&ValidatedRaftAction::RestartNode {
            node_id: old_leader,
        })
        .expect("restart succeeds");
    cluster.advance_ms(300);

    for node in cluster.nodes() {
        assert!(node.alive);
        assert_eq!(node.commit_index, 2);
        assert_eq!(node.log.len(), 2);
        assert_eq!(node.log[0].command, "before:crash");
        assert_eq!(node.log[1].command, "after:failover");
    }
    cluster
        .verify_safety_invariants()
        .expect("safety holds after failover and recovery");
}

#[test]
fn oracle_4_split_brain_3v2_commit_and_minority_rollback_on_heal() {
    let mut cluster = RaftCluster::new_seeded(RAFT_DEFAULT_SEED);
    cluster.advance_ms(450);

    let minority_leader = cluster.current_leader().expect("initial leader");
    cluster
        .apply_action(&ValidatedRaftAction::Propose {
            command: "base:v1".to_owned(),
            target_node: None,
        })
        .expect("base entry proposed");
    cluster.advance_ms(200);
    assert_eq!(cluster.committed_count(), 1);

    // Partition 3-vs-2: isolates current leader into 2-node minority.
    cluster
        .apply_action(&ValidatedRaftAction::Partition3v2)
        .expect("partition succeeds");
    assert!(cluster.network().partition_active);
    assert_eq!(cluster.network().group_of(minority_leader), 1);

    // Propose to the isolated minority leader: must stay uncommitted!
    let ack_minor = cluster
        .apply_action(&ValidatedRaftAction::Propose {
            command: "minor:uncommitted".to_owned(),
            target_node: Some(minority_leader),
        })
        .expect("minority leader accepts uncommitted entry");
    assert_eq!(ack_minor.log_index, Some(2));
    assert!(!ack_minor.committed);

    // Advance enough for 3-node majority to time out and elect a new higher-term leader.
    cluster.advance_ms(800);
    let majority_leader = cluster.current_leader().expect("majority leader elected");
    assert_ne!(majority_leader, minority_leader);
    assert_eq!(cluster.network().group_of(majority_leader), 0);

    // Minority entry must NOT have committed.
    assert_eq!(
        cluster.nodes()[(minority_leader - 1) as usize].commit_index,
        1
    );

    // Majority commits a conflicting entry at index 2 with higher term.
    cluster
        .apply_action(&ValidatedRaftAction::Propose {
            command: "major:committed".to_owned(),
            target_node: Some(majority_leader),
        })
        .expect("majority leader accepts command");
    cluster.advance_ms(250);
    assert_eq!(
        cluster.nodes()[(majority_leader - 1) as usize].commit_index,
        2
    );

    // Heal network and observe minority rollback + full convergence.
    cluster
        .apply_action(&ValidatedRaftAction::HealNetwork)
        .expect("heal succeeds");
    cluster.advance_ms(600);

    assert!(
        cluster.rollbacks_count() >= 1,
        "expected >= 1 rolled-back uncommitted minority entry, got {}",
        cluster.rollbacks_count()
    );
    for node in cluster.nodes() {
        assert_eq!(node.commit_index, 2);
        assert_eq!(node.log.len(), 2);
        assert_eq!(node.log[0].command, "base:v1");
        assert_eq!(node.log[1].command, "major:committed");
    }
    cluster
        .verify_safety_invariants()
        .expect("all safety invariants hold after split-brain rollback");
}

#[test]
fn oracle_5_quorum_loss_stays_faithfully_stalled_until_restart() {
    let mut cluster = RaftCluster::new_seeded(RAFT_DEFAULT_SEED);
    cluster.advance_ms(450);

    for id in 1..=3 {
        cluster
            .apply_action(&ValidatedRaftAction::KillNode { node_id: id })
            .expect("kill succeeds");
    }
    assert_eq!(cluster.alive_count(), 2);
    assert!(!cluster.quorum_available());

    // Advance 2,000 ms virtual: if an alive leader existed before, kill it too so zero leaders remain.
    if cluster.current_leader().is_some() {
        cluster
            .apply_action(&ValidatedRaftAction::KillLeader)
            .expect("kill remaining leader");
    }

    cluster.advance_ms(2_000);
    assert_eq!(
        cluster.current_leader(),
        None,
        "no synthetic leader may be elected without quorum"
    );
    assert_eq!(
        cluster.apply_action(&ValidatedRaftAction::Propose {
            command: "should:fail".to_owned(),
            target_node: None,
        }),
        Err(ConsensusError::NoLeader)
    );

    // RestartAll restores quorum and elects a real leader.
    cluster
        .apply_action(&ValidatedRaftAction::RestartAll)
        .expect("restart all succeeds");
    assert_eq!(cluster.alive_count(), 5);
    assert!(cluster.quorum_available());

    cluster.advance_ms(600);
    assert!(cluster.current_leader().is_some());
    cluster
        .verify_safety_invariants()
        .expect("safety holds after quorum recovery");
}

#[test]
fn oracle_6_log_capacity_and_virtual_network_overflow_caps() {
    let mut cluster = RaftCluster::new_seeded(RAFT_DEFAULT_SEED);
    cluster.advance_ms(450);
    assert!(cluster.current_leader().is_some());

    for i in 1..=RAFT_MAX_LOG_ENTRIES {
        cluster
            .apply_action(&ValidatedRaftAction::Propose {
                command: format!("cmd-{i}"),
                target_node: None,
            })
            .expect("within 64-entry cap");
    }
    assert_eq!(
        cluster.apply_action(&ValidatedRaftAction::Propose {
            command: "cmd-65".to_owned(),
            target_node: None,
        }),
        Err(ConsensusError::LogFull {
            cap: RAFT_MAX_LOG_ENTRIES
        })
    );

    // Verify virtual network queue hard cap of 256 in-flight packets.
    let mut net = VirtualNetwork::new();
    let mut prng = SplitMix64::new(77);
    for _ in 0..RAFT_MAX_INFLIGHT_PACKETS {
        let outcome = net.send(
            0,
            OutboundRpc {
                from: 1,
                to: 2,
                rpc: RaftRpc::RequestVoteReply {
                    term: 1,
                    vote_granted: true,
                },
            },
            &mut prng,
        );
        assert!(matches!(outcome, SendOutcome::Queued { .. }));
    }
    assert_eq!(net.inflight_len(), RAFT_MAX_INFLIGHT_PACKETS);

    let overflow = net.send(
        0,
        OutboundRpc {
            from: 1,
            to: 2,
            rpc: RaftRpc::RequestVoteReply {
                term: 1,
                vote_granted: true,
            },
        },
        &mut prng,
    );
    assert_eq!(overflow, SendOutcome::DroppedOverflow);
    assert_eq!(net.packets_dropped_overflow, 1);
    assert_eq!(net.inflight_len(), RAFT_MAX_INFLIGHT_PACKETS);
}

#[test]
fn oracle_7_safety_invariants_hold_across_30_seeds_of_randomized_chaos() {
    for seed_idx in 0..30u64 {
        let seed = 10_000 + seed_idx * 7_919;
        let mut chaos_rng = SplitMix64::new(seed ^ 0xA5A5_5A5A);
        let mut cluster = RaftCluster::new_seeded(seed);

        for tick in 0..350u32 {
            cluster.step_tick();

            // Inject a random chaos action roughly every 25 ticks (250 ms virtual).
            if tick > 0 && tick % 25 == 0 {
                let roll = chaos_rng.range_inclusive_u32(0, 7);
                let action = match roll {
                    0 => ValidatedRaftAction::KillLeader,
                    1 => ValidatedRaftAction::KillNode {
                        node_id: chaos_rng.range_inclusive_u32(1, 5) as u8,
                    },
                    2 => ValidatedRaftAction::RestartAll,
                    3 => ValidatedRaftAction::Partition3v2,
                    4 => ValidatedRaftAction::HealNetwork,
                    5 => ValidatedRaftAction::SetNetworkFaults {
                        delay_ms: chaos_rng.range_inclusive_u32(0, 300),
                        drop_rate_pct: chaos_rng.range_inclusive_u32(0, 35) as u8,
                    },
                    _ => ValidatedRaftAction::Propose {
                        command: format!("fuzz-{seed_idx}-{tick}"),
                        target_node: None,
                    },
                };
                let _ = cluster.apply_action(&action);
            }

            cluster
                .verify_safety_invariants()
                .unwrap_or_else(|msg| panic!("seed {seed} tick {tick}: {msg}"));
        }

        // Heal and restart all at end of fuzz run and verify safety continues to hold during convergence.
        let _ = cluster.apply_action(&ValidatedRaftAction::HealNetwork);
        let _ = cluster.apply_action(&ValidatedRaftAction::SetNetworkFaults {
            delay_ms: 0,
            drop_rate_pct: 0,
        });
        let _ = cluster.apply_action(&ValidatedRaftAction::RestartAll);
        for tick in 0..100u32 {
            cluster.step_tick();
            cluster
                .verify_safety_invariants()
                .unwrap_or_else(|msg| panic!("seed {seed} convergence tick {tick}: {msg}"));
        }
    }
}

#[test]
fn preset_scenarios_and_warmed_cluster_all_verify_safety() {
    let warmed = RaftCluster::new_warmed(RAFT_DEFAULT_SEED);
    assert!(warmed.current_leader().is_some());
    assert_eq!(warmed.committed_count(), 2);
    assert!(
        warmed
            .nodes()
            .iter()
            .all(|n| n.alive && n.commit_index == 2)
    );
    assert!(
        warmed
            .nodes()
            .iter()
            .filter(|n| n.role == RaftRole::Leader)
            .count()
            == 1
    );
    warmed.verify_safety_invariants().expect("warmed safe");

    for preset in [
        RaftScenarioPreset::LeaderFailover,
        RaftScenarioPreset::SplitBrainRollback,
        RaftScenarioPreset::FlakyNetwork,
    ] {
        let req = validated_replay(RAFT_DEFAULT_SEED, preset, 3_200, vec![]);
        let outcome = run_deterministic_replay(&req);
        assert!(outcome.safety_verified, "preset {preset:?} must be safe");
        assert!(
            outcome.committed_count >= 1,
            "preset {preset:?} should commit at least 1 entry"
        );
        if preset == RaftScenarioPreset::SplitBrainRollback {
            assert!(
                outcome.rollbacks_count >= 1,
                "SplitBrainRollback preset must demonstrate >= 1 minority rollback"
            );
        }
    }

    // Custom live-history replay reproduces exact live digest when started from tick 0.
    let snap = warmed.snapshot();
    let live_replay_req = validated_replay(
        snap.seed,
        RaftScenarioPreset::CustomSchedule,
        snap.tick_ms,
        snap.recorded_faults.clone(),
    );
    let replay_out = run_deterministic_replay(&live_replay_req);
    assert!(replay_out.safety_verified);
    assert_eq!(
        replay_out.state_digest_hex, snap.state_digest_hex,
        "replaying recorded_faults from tick 0 must reproduce bit-exact live state_digest_hex"
    );

    // Custom schedule with explicit KillNode action works cleanly.
    let custom = validated_replay(
        777,
        RaftScenarioPreset::CustomSchedule,
        1_200,
        vec![RaftScheduledFault {
            at_ms: 400,
            action: RaftChaosAction::KillNode { node_id: 1 },
        }],
    );
    let out = run_deterministic_replay(&custom);
    assert!(out.safety_verified);
    assert!(!out.final_nodes[0].alive);
}

#[test]
fn redteam_figure2_step5_commit_index_clamps_to_matched_not_conflicting_tail() {
    let mut prng = SplitMix64::new(101);
    let mut follower = NodeState::new(2, &mut prng);
    follower.current_term = 1;
    follower.commit_index = 1;
    follower.log = vec![
        RaftLogEntry {
            index: 1,
            term: 1,
            command: "committed:v1".to_owned(),
        },
        RaftLogEntry {
            index: 2,
            term: 1,
            command: "stale:uncommitted-2".to_owned(),
        },
        RaftLogEntry {
            index: 3,
            term: 1,
            command: "stale:uncommitted-3".to_owned(),
        },
    ];

    let mut out = Vec::new();
    // Leader in term 2 sends empty heartbeat matching prev_log_index = 1 with leader_commit = 3.
    let eff = follower.handle_rpc(
        1,
        RaftRpc::AppendEntries {
            term: 2,
            leader_id: 1,
            prev_log_index: 1,
            prev_log_term: 1,
            entries: vec![],
            leader_commit: 3,
        },
        &mut prng,
        &mut out,
    );
    assert_eq!(eff.commit_advanced, None);
    assert_eq!(
        follower.commit_index, 1,
        "empty heartbeat must NOT commit unverified conflicting suffix entries 2..=3"
    );

    // Subsequent AE with term-2 entry at index 2 must cleanly roll back both stale entries.
    let eff2 = follower.handle_rpc(
        1,
        RaftRpc::AppendEntries {
            term: 2,
            leader_id: 1,
            prev_log_index: 1,
            prev_log_term: 1,
            entries: vec![RaftLogEntry {
                index: 2,
                term: 2,
                command: "authoritative:v2".to_owned(),
            }],
            leader_commit: 2,
        },
        &mut prng,
        &mut out,
    );
    assert_eq!(eff2.rolled_back_entries, 2);
    assert_eq!(follower.commit_index, 2);
    assert_eq!(follower.log.len(), 2);
    assert_eq!(follower.log[1].command, "authoritative:v2");
}

#[test]
fn redteam_stale_ae_rejection_never_rewinds_next_index_below_match_index() {
    let mut prng = SplitMix64::new(202);
    let mut leader = NodeState::new(1, &mut prng);
    leader.role = RaftRole::Leader;
    leader.current_term = 3;
    leader.leader_id = Some(1);
    for i in 1..=5u32 {
        leader.log.push(RaftLogEntry {
            index: i,
            term: 3,
            command: format!("entry-{i}"),
        });
    }
    // Peer N2 already confirmed match_index = 4, next_index = 5.
    leader.match_index[1] = 4;
    leader.next_index[1] = 5;

    let mut out = Vec::new();
    let _ = leader.handle_rpc(
        2,
        RaftRpc::AppendEntriesReply {
            term: 3,
            success: false,
            match_index: 0,
            conflict_index: 1,
        },
        &mut prng,
        &mut out,
    );
    assert_eq!(
        leader.next_index[1], 5,
        "stale conflict_index=1 must never rewind next_index below match_index + 1"
    );
    assert!(
        out.is_empty(),
        "stale rejection must not amplify redundant full-log AppendEntries retries"
    );
}

#[test]
fn redteam_crash_restart_preserves_term_and_voted_for_preventing_double_vote() {
    let mut prng = SplitMix64::new(303);
    let mut node = NodeState::new(3, &mut prng);
    let mut out = Vec::new();

    // Grant vote to Candidate N1 in term 2.
    let _ = node.handle_rpc(
        1,
        RaftRpc::RequestVote {
            term: 2,
            candidate_id: 1,
            last_log_index: 0,
            last_log_term: 0,
        },
        &mut prng,
        &mut out,
    );
    assert_eq!(node.current_term, 2);
    assert_eq!(node.voted_for, Some(1));

    // Crash and restart node: term and voted_for must persist.
    node.kill();
    assert!(!node.alive);
    node.restart(&mut prng);
    assert!(node.alive);
    assert_eq!(node.current_term, 2);
    assert_eq!(node.voted_for, Some(1));

    // Second Candidate N2 in same term 2 must be denied!
    out.clear();
    let _ = node.handle_rpc(
        2,
        RaftRpc::RequestVote {
            term: 2,
            candidate_id: 2,
            last_log_index: 0,
            last_log_term: 0,
        },
        &mut prng,
        &mut out,
    );
    assert!(matches!(
        out.first().map(|r| &r.rpc),
        Some(RaftRpc::RequestVoteReply {
            term: 2,
            vote_granted: false
        })
    ));
}

#[test]
fn redteam_warmed_default_seed_snapshot_packet_conservation() {
    let warmed = RaftCluster::new_warmed(RAFT_DEFAULT_SEED);
    let snap = warmed.snapshot();
    let accounted = snap.packets_delivered
        + snap.packets_dropped_partition
        + snap.packets_dropped_fault
        + snap.packets_dropped_overflow
        + u64::from(snap.inflight_count);
    assert_eq!(
        snap.packets_sent, accounted,
        "virtual network must conserve every sent packet"
    );
    assert_eq!(snap.state_digest_hex, "19dc1819834d4972");
    assert_eq!(snap.current_leader, Some(3));
    let mut buf = Vec::new();
    let env = protocol_schema::ServerEnvelope {
        v: protocol_schema::PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 0,
        msg: protocol_schema::ServerMessage::RaftSnapshot(snap),
    };
    protocol_schema::encode_server_frame(&env, &mut buf)
        .expect("warmed baseline snapshot must pass protocol-schema validation");
}
