# Technical Spec 22 — Consensus & Chaos in a Box (Module 04)

## 1. Metadata & Ownership Mode

- **Status:** `LOCKED` (approved under user-directed full-automation mode from frozen Brief 07)
- **Target Paths & Ownership Modes:**
  - `crates/protocol-schema` — `shared-contract` (Status is `LOCKED`)
  - `crates/lab-consensus` — `agent-delegated` (+ Rust concept walkthrough for human review)
  - `crates/server-control` — `agent-delegated`
  - `web-ui/` — `agent-delegated`
  - `content/tools/mission-control.md` (architecture summary sync only) — `agent-delegated`
- **Linked Requirements Brief:** `docs/briefs/07-raft-chaos.md` (`FROZEN`)
- **Dependencies Added:** **None.** Zero additions to root `Cargo.toml` or `web-ui/package.json` (`ADR-0001` preserved). Deterministic 64-bit SplitMix64 PRNG and FNV-1a 64-bit state digest are implemented in pure safe Rust (`#![forbid(unsafe_code)]`) inside `crates/lab-consensus`.

---

## 2. Scope & Explicit Non-Goals

- **In Scope:**
  1. Additive `PROTOCOL_VERSION = 1` wire contracts + `ts-rs` TypeScript bindings in `crates/protocol-schema` (`src/raft.rs`, `src/constants.rs`, `src/wire.rs`) for live Raft snapshots, interactive chaos/proposal actions, cluster reset with seed, and private isolated deterministic seed replays.
  2. New pure-Rust, zero-unsafe, panic-denied crate `crates/lab-consensus` implementing a fixed 5-node Raft state machine (`Follower`, `Candidate`, `Leader`) with randomized seeded election timeouts, `RequestVote`, `AppendEntries` heartbeats & log replication, quorum commit advancement (`>= 3` of `5`), log conflict backtracking & uncommitted minority rollback, virtual network router (3-vs-2 partition, injected delay, packet drop, bounded in-flight queue), deterministic SplitMix64 PRNG + 64-bit FNV-1a state digest, and isolated deterministic replay runner with built-in chaos presets.
  3. Dedicated lightweight serialized consensus worker lane in `crates/server-control` (`src/raft_worker.rs`) running asynchronously on `rt-workload` (zero extra blocking OS threads), independent of the `5 s` CPU benchmark queue and Binary WAL lane, auto-pausing ticks whenever `0` `/lab` WebSocket clients are connected (`0%` idle CPU), with bounded request channel (`32`), bounded per-IP rate limiter (`<= 4,096` IPs: `500 ms` chaos/propose, `2,000 ms` reset, `1,000 ms` replay), lock-free `ArcSwap<RaftStateSnapshot>` initial WS push, and `10 Hz` latest-wins `watch` broadcast.
  4. Unlocking tab `04 Raft Chaos` (`LIVE`) on `/lab` (`web-ui/`): pre-populated deterministic initial HTML snapshot (zero `--` placeholders for crawlers), `/lab?tab=raft` deep-link support, HiDPI 5-node topology & live RPC packet canvas, chaos control deck, 5-node replicated log/commit matrix, and private Deterministic Seed Replay panel.
- **Explicit Non-Goals:** Log compaction / `InstallSnapshot`, dynamic cluster membership changes, Pre-Vote / leadership transfer, on-disk Raft persistence, arbitrary custom graph cuts beyond 3-vs-2 & per-node kill, shared-cluster pause, or any telemetry/WS elements on editorial routes (`/`, `/articles*`, `/tools*`, `/about`).

---

## 3. Public Contracts & Constants

### 3.1 `crates/protocol-schema` (`constants.rs`, `raft.rs`, `wire.rs`)

```rust
pub const RAFT_NODE_COUNT: u8 = 5;
pub const RAFT_QUORUM_SIZE: u8 = 3;
pub const RAFT_TICK_MS: u32 = 10;
pub const RAFT_MIN_ELECTION_TIMEOUT_MS: u32 = 150;
pub const RAFT_MAX_ELECTION_TIMEOUT_MS: u32 = 300;
pub const RAFT_HEARTBEAT_INTERVAL_MS: u32 = 50;
pub const RAFT_BASE_LINK_LATENCY_MS: u32 = 20;
pub const RAFT_MAX_LOG_ENTRIES: usize = 64;
pub const RAFT_MIN_COMMAND_BYTES: usize = 1;
pub const RAFT_MAX_COMMAND_BYTES: usize = 32;
pub const RAFT_MAX_INFLIGHT_PACKETS: usize = 256;
pub const RAFT_SNAPSHOT_PACKETS_CAP: usize = 32;
pub const RAFT_RECENT_EVENTS_CAP: usize = 48;
pub const RAFT_MAX_DELAY_MS: u32 = 1_000;
pub const RAFT_MAX_DROP_RATE_PCT: u8 = 50;
pub const RAFT_MIN_REPLAY_HORIZON_MS: u32 = 100;
pub const RAFT_MAX_REPLAY_HORIZON_MS: u32 = 10_000;
pub const RAFT_MAX_REPLAY_ACTIONS: usize = 16;
pub const RAFT_MAX_REPLAY_EVENTS: usize = 64;
pub const RAFT_DEFAULT_SEED: u64 = 42_042;
```

Wire additions (all deriving `Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS`; all `u64` fields validated `<= MAX_SAFE_JS_INT`; node IDs strictly `1..=5`; command payloads trimmed non-empty printable ASCII `0x20..=0x7E`, `1..=32` B):

- `RaftRole` (`snake_case`): `Follower` | `Candidate` | `Leader`.
- `RaftRpcKind` (`snake_case`): `RequestVote` | `RequestVoteReply` | `AppendEntries` | `AppendEntriesReply`.
- `RaftEventKind` (`snake_case`): `ElectionStarted` | `LeaderElected` | `ClientProposed` | `EntryCommitted` | `LogRolledBack` | `NodeKilled` | `NodeRestarted` | `Partitioned` | `Healed` | `FaultConfigChanged` | `PacketDropped` | `ClusterReset`.
- `RaftScenarioPreset` (`snake_case`): `LeaderFailover` | `SplitBrainRollback` | `FlakyNetwork` | `CustomSchedule`.
- `RaftChaosAction` (`tag = "action", rename_all = "snake_case"`):
  - `KillLeader`
  - `KillNode { node_id: u8 }`
  - `RestartNode { node_id: u8 }`
  - `RestartAll`
  - `Partition3v2`
  - `HealNetwork`
  - `SetNetworkFaults { delay_ms: u32, drop_rate_pct: u8 }`
  - `Propose { command: String, target_node: Option<u8> }`
- `RaftActionRequest`: wrapper / direct enum payload validated via `ValidatedRaftAction` (`node_id` in `1..=5`, `delay_ms <= 1_000`, `drop_rate_pct <= 50`, `command` printable ASCII `1..=32` B).
- `RaftResetRequest`: `{ seed: u64 }` -> `ValidatedRaftReset` (`seed <= MAX_SAFE_JS_INT`).
- `RaftScheduledFault`: `{ at_ms: u32, action: RaftChaosAction }` (`at_ms` quantized or validated `<= horizon_ms`).
- `RaftReplayRequest`: `{ seed: u64, preset: RaftScenarioPreset, horizon_ms: u32, schedule: Vec<RaftScheduledFault> }` -> `ValidatedRaftReplay` (`seed <= MAX_SAFE_JS_INT`, `horizon_ms` in `100..=10_000`, `schedule.len() <= 16`, every `at_ms <= horizon_ms` and valid action; non-`CustomSchedule` presets ignore or forbid conflicting non-empty custom schedules—specifically, `schedule` must be empty unless `preset == CustomSchedule`).
- `ClientMessage` / `StrictClientMessage` (`deny_unknown_fields`):
  - `RaftAction(RaftChaosAction)`
  - `RaftReset(RaftResetRequest)`
  - `RaftReplay(RaftReplayRequest)`
- `ValidatedClientCommand`: corresponding 3 validated variants.
- `RaftLogEntry`: `{ index: u32, term: u32, command: String }`.
- `RaftNodeView`: `{ node_id: u8, role: RaftRole, term: u32, voted_for: Option<u8>, leader_id: Option<u8>, alive: bool, partition_group: u8, election_elapsed_ms: u32, election_timeout_ms: u32, commit_index: u32, last_log_index: u32, last_log_term: u32, log: Vec<RaftLogEntry> }`.
- `RaftPacketView`: `{ packet_id: u64, from: u8, to: u8, kind: RaftRpcKind, term: u32, sent_at_ms: u32, deliver_at_ms: u32, entries_count: u8, granted_or_ok: Option<bool> }`.
- `RaftEventRecord`: `{ seq: u64, at_ms: u32, term: u32, node_id: Option<u8>, kind: RaftEventKind, summary: String }` (`summary.len() <= 128`).
- `RaftStateSnapshot`: `{ seed: u64, tick_ms: u32, state_digest_hex: String, partition_active: bool, delay_ms: u32, drop_rate_pct: u8, alive_count: u8, quorum_available: bool, current_leader: Option<u8>, highest_term: u32, committed_count: u32, elections_started: u32, leader_changes: u32, rollbacks_count: u32, packets_sent: u64, packets_delivered: u64, packets_dropped_partition: u64, packets_dropped_fault: u64, packets_dropped_overflow: u64, inflight_count: u16, nodes: Vec<RaftNodeView>, inflight_packets: Vec<RaftPacketView>, recent_events: Vec<RaftEventRecord>, recorded_faults: Vec<RaftScheduledFault> }`.
  - Note: `recorded_faults` stores up to `16` latest live chaos/propose actions stamped at their exact virtual `tick_ms` since the last seed reset, enabling one-click **"Replay Live History"** in the isolated Deterministic Replay panel!
- `RaftActionAck`: `{ action_label: String, at_ms: u32, term: u32, affected_node: Option<u8>, log_index: Option<u32>, committed: bool }`.
- `RaftReplayOutcome`: `{ seed: u64, preset: RaftScenarioPreset, horizon_ms: u32, elapsed_us: u64, state_digest_hex: String, final_term: u32, final_leader: Option<u8>, committed_count: u32, elections_started: u32, leader_changes: u32, rollbacks_count: u32, packets_sent: u64, packets_delivered: u64, packets_dropped: u64, safety_verified: bool, final_nodes: Vec<RaftNodeView>, trace: Vec<RaftEventRecord> }`.
- `ServerMessage`:
  - `RaftSnapshot(RaftStateSnapshot)`
  - `RaftActionResult(RaftActionAck)`
  - `RaftReplayResult(RaftReplayOutcome)`
- `RejectionCode`: add `RaftNoLeader` and `RaftLogFull` while preserving all existing variants.

### 3.2 `crates/lab-consensus` (New Crate — `#![forbid(unsafe_code)]`, Deny Panics)

Module map:
- `src/lib.rs`: crate root, public re-exports, `#![forbid(unsafe_code)]`, panic/indexing denies.
- `src/prng.rs`: deterministic `SplitMix64` PRNG + `Fnv1a64` state digest hasher.
- `src/error.rs`: typed `ConsensusError` enum (`NoLeader`, `LogFull`, `InvalidNode`, `InvalidSchedule`).
- `src/node.rs`: `NodeState` pure Raft node state machine (`Follower` / `Candidate` / `Leader`, Figure 2 RPC handlers, fast conflict backtracking, crash/restart preserving persistent term/voted_for/log).
- `src/network.rs`: `VirtualNetwork` router (partition groups, injected delay, seeded drop rate, `<= 256` packet cap, deterministic `(deliver_at_ms, packet_id)` ordering).
- `src/cluster.rs`: `RaftCluster` (`new_seeded`, `step_tick`, `advance_ms`, `apply_action`, `reset`, `snapshot`, `verify_safety_invariants`, `state_digest_hex`).
- `src/replay.rs`: `run_deterministic_replay(&ValidatedRaftReplay) -> RaftReplayOutcome` + preset schedule builders (`LeaderFailover`, `SplitBrainRollback`, `FlakyNetwork`).

---

## 4. Data Layout / Execution Mechanics

### 4.1 Pure Raft State Transitions (Figure 2 Safety)

- **All Nodes:** Receiving any RPC with `rpc.term > node.current_term` updates `current_term = rpc.term`, transitions to `Follower`, sets `voted_for = None`, clears vote bitmask.
- **Election Timeout (`Follower` / `Candidate`):** When `alive && election_elapsed_ms >= election_timeout_ms`, increment `current_term`, become `Candidate`, set `voted_for = Some(self.id)`, set `votes_granted = 1 << idx`, draw next `election_timeout_ms` in `150..=300` (multiple of `10 ms`), emit `RequestVote` to all 4 peers.
- **Vote Grant (`RequestVote`):** Grant iff `req.term >= current_term` AND `(voted_for.is_none() || voted_for == Some(req.candidate_id))` AND `(req.last_log_term, req.last_log_index) >= (my_last_term, my_last_index)`. Reset `election_elapsed_ms = 0` only when granting vote.
- **Quorum Win:** On `RequestVoteReply` with `term == current_term && vote_granted`, set peer bit in `votes_granted`; if `votes_granted.count_ones() >= 3`, become `Leader`, initialize `next_index = [last_log_index + 1; 5]`, `match_index = [0; 5]`, immediately send `AppendEntries` heartbeats to all 4 peers.
- **Log Replication & Rollback (`AppendEntries`):** If `req.term >= current_term`, become `Follower`, record `leader_id = Some(req.leader_id)`, reset `election_elapsed_ms = 0`. Check `prev_log_index`/`prev_log_term`; on mismatch reply `success = false` with backtracking `conflict_index`. On match, truncate any conflicting suffix (strictly `> commit_index`, counting rolled-back entries in `rollbacks_count`), append remaining entries up to `64`, and advance `commit_index = commit_index.max(req.leader_commit.min(matched))` where `matched = (prev_log_index + entries.len()).min(last_log_index)` (Figure 2 Step 5).
- **Leader Commit Rule:** On `AppendEntriesReply(success = true)` in `current_term`, update `match_index[peer]` / `next_index[peer]`; advance `commit_index` to the highest `N > commit_index` with `log[N-1].term == current_term` replicated on `>= 3` nodes (including self).
- **Deterministic 3-vs-2 Partition:** If an alive `Leader` `L` exists when `Partition3v2` fires, isolate `{L, (L % 5) + 1}` in group `1` (2-node minority) and the remaining 3 nodes in group `0` (3-node majority); otherwise `{4, 5}` in group `1` and `{1, 2, 3}` in group `0`.
- **Startup Warmup:** `RaftCluster::new_seeded(RAFT_DEFAULT_SEED)` advances `400 ms` virtual (`40` ticks) to elect Term 1 Leader and commits `2` deterministic seed commands (`init=raft-v1`, `quorum=3of5`), advancing another `150 ms` so all 5 nodes show converged committed state on boot.

### 4.2 Dedicated Concurrency Lane (`crates/server-control`)

- `ControlHub` holds `raft_snapshot: Arc<ArcSwap<RaftStateSnapshot>>`, `raft_snapshot_tx: watch::Sender<(u64, RaftStateSnapshot)>`, `raft_tx: mpsc::Sender<RaftWorkItem>` (`cap = 32`), `raft_rate_limiter: Mutex<RaftRateLimiter>` (`<= 4,096` IP entries; `500 ms` action / `2,000 ms` reset / `1,000 ms` replay), and `viewers_active_tx: watch::Sender<bool>`.
- `run_raft_worker` runs asynchronously on `rt-workload` (zero blocking OS threads):
  - When `!*viewers_active_rx.borrow()`, the tick timer is **not** polled (`0%` idle CPU); it waits solely for `viewers_active_rx.changed()`, incoming `raft_rx` (if any), or `shutdown_rx`.
  - When `*viewers_active_rx.borrow()`, a `100 ms` `MissedTickBehavior::Skip` interval advances the cluster by `1` virtual step (`10 ms` per visual `100 ms` broadcast = `0.1x` slow-motion human-readable pacing, so a `200 ms` election timeout takes `2.0 s` real-time and a `50 ms` heartbeat pulses every `0.5 s` — effortlessly scannable by human eyes! Wait: let's verify! At `10 ms` virtual per `100 ms` real-time, `20 ms` link latency takes `200 ms` real-time so packets visibly fly across the canvas, `50 ms` heartbeat pulses every `0.5 s`, `150..300 ms` election takes `1.5..3.0 s`, and `300 ms` injected delay visibly slows packets to `3.0 s`!).
  - Every tick publishes the updated snapshot to `ArcSwap` + `raft_snapshot_tx`.
  - Incoming `RaftAction` / `RaftReset` apply immediately to the live cluster, update `ArcSwap` + `raft_snapshot_tx`, and send `RaftActionResult` (or `JobRejected { RaftNoLeader | RaftLogFull }`) to requester.
  - Incoming `RaftReplay` executes `run_deterministic_replay` on an isolated fresh cluster and returns `RaftReplayResult` privately to the requester's `direct_tx`.
- On WS connect (`ws.rs`), after initial `QueueStatus` and `WalSnapshot`, send `ServerMessage::RaftSnapshot(hub.latest_raft_snapshot())` directly from `ArcSwap`.

---

## 5. Failure & Safety Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| `node_id` outside `1..=5`, `delay_ms > 1000`, `drop_rate_pct > 50`, `horizon_ms` outside `100..=10000` | `TryFrom` in `protocol-schema` before queuing | Reject with `ProtocolError::FieldOutOfBounds` -> `ServerError` | `<= 16 KiB` ingress frame |
| Empty, `> 32 B`, or non-printable-ASCII `command` | `validate_ascii_field` in `protocol-schema` | Reject with `ProtocolError::FieldOutOfBounds` -> `ServerError` | `0` worker allocations |
| `schedule.len() > 16`, `at_ms > horizon_ms`, or custom schedule paired with non-`CustomSchedule` preset | `TryFrom<RaftReplayRequest>` | Reject with `ProtocolError::FieldOutOfBounds` -> `ServerError` | `0` replay ticks run |
| Flood of chaos/reset/replay commands from 1 IP or rotating IPs | `RaftRateLimiter` (`500 / 2000 / 1000 ms`, `4,096` IP cap) + `mpsc(32)` | Immediate `JobRejected { RateLimited / QueueFull }` | `<= 4,096` map entries + `32` queued cmds |
| `Propose` when no alive Leader exists (or targeted node is not Leader) | `RaftCluster::apply_action` | Return `JobRejected { code: RaftNoLeader }`; zero mutation | `O(1)` check |
| `Propose` when leader log already has `64` entries | `RaftCluster::apply_action` | Return `JobRejected { code: RaftLogFull }`; preserve log | `0` extra log entries |
| All `>= 3` nodes killed or prolonged partition | Quorum check `< 3` alive in group | Cluster stays faithfully stalled; zero synthetic leader | Constant `O(1)` memory |
| In-flight virtual network queue reaches `256` packets | `VirtualNetwork::enqueue` cap check | Drop packet deterministically; increment `packets_dropped_overflow` | Fixed `<= 256` packets |
| Worst-case `RaftStateSnapshot` (`5 x 64` max-len entries + `32` packets + `48` events) | `encode_server_frame` size check (`<= 65,536 B`) | Verified strictly `< 64 KiB` by automated acceptance test | `< 30 KiB` serialized |
| Zero connected `/lab` viewers | `viewers_active_rx == false` | Worker stops interval ticker completely | `0%` idle CPU |

---

## 6. Falsifiable Acceptance Oracles

1. **Bit-Exact Determinism Oracle:** Running `run_deterministic_replay` twice with identical `(seed, preset, horizon_ms, schedule)` yields byte-identical `state_digest_hex`, `final_nodes`, `trace`, and packet counters; different seeds diverge.
2. **Leader Election & Heartbeat Stability Oracle:** Starting a fresh 5-node cluster with `RAFT_DEFAULT_SEED` elects exactly `1` Leader within `<= 500 ms` virtual, maintains `0` spurious re-elections over the next `2,000 ms` virtual under healthy network conditions, and passes `verify_safety_invariants()`.
3. **Kill Leader Failover Oracle:** Electing a Leader, killing it via `KillLeader`, and advancing `<= 800 ms` virtual elects a new Leader from the remaining `4` nodes at a strictly higher term while preserving all previously committed log entries.
4. **3-vs-2 Split-Brain Commit & Minority Rollback Oracle:** Proposing an entry under a healthy Leader commits across all 5 nodes; invoking `Partition3v2` isolates the old Leader into the 2-node minority; proposing `minor=uncommitted` to the old minority Leader leaves it uncommitted (`commit_index` unchanged); the 3-node majority elects a higher-term Leader and commits `major=committed`; invoking `HealNetwork` and advancing `600 ms` virtual causes the minority nodes to step down, roll back `minor=uncommitted` (`rollbacks_count >= 1`), and converge byte-for-byte with `major=committed`.
5. **Quorum Loss Honesty & Recovery Oracle:** Killing `3` of `5` nodes leaves `quorum_available == false`, elects `0` new leaders over `2,000 ms` virtual, and rejects `Propose` with `NoLeader`; `RestartAll` restores quorum and elects a Leader cleanly.
6. **Log Capacity & Virtual Queue Cap Oracles:** Proposing `65` commands returns `Err(ConsensusError::LogFull)` on the `65`th while keeping all `64` entries intact; flooding packets beyond `256` in-flight drops excess deterministically and increments `packets_dropped_overflow`.
7. **Safety Invariant Fuzz Oracle:** Across `>= 25` distinct seeds × randomized chaos schedules (kills, restarts, partitions, heals, `300 ms` delay, `35%` drop, proposals), `verify_safety_invariants()` holds on **every single tick**: at most 1 leader per term, Log Matching across all pairs of nodes, and monotonic non-overwritten committed entries.
8. **Protocol Wire, Worst-Case Frame Size & `ts-rs` Parity Oracle:** `decode_client_frame` rejects out-of-bounds node IDs/delay/drop/horizon/schedule/non-ASCII commands and unknown fields; worst-case `RaftStateSnapshot` and `RaftReplayOutcome` encode strictly `< MAX_SERVER_FRAME_BYTES` (`65,536 B`); generated `ts-rs` bindings match `web-ui/src/generated/protocol/` byte-for-byte.
9. **Control-Plane Isolation, Idle Pause & Concurrency Oracle (`server-control`):** Connecting to `/ws` immediately receives `RaftSnapshot` with a live elected leader; `RaftAction` mutates and broadcasts to a second connected viewer; `RaftReplay` returns `RaftReplayResult` privately to requester without mutating the shared cluster's `state_digest_hex`; per-IP cooldowns return `RateLimited`; Raft actions remain responsive during an active Load Arena job; editorial routes (`/`, `/articles`, `/tools`, `/about`) contain zero Raft/HUD markup.
10. **Quality Gate Oracle:** `./scripts/quality-gates.sh` exits `0` with zero warnings across TypeScript (`typecheck`, `test`, `build`), Rust (`fmt`, `clippy -D warnings`, `test --workspace`), bundle verification, and ops deploy tests.
