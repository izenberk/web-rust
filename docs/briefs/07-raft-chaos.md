# Requirements Brief 07 — Consensus & Chaos in a Box (Module 04)

> **Status:** FROZEN
> **Target Module:** Systems Lab Module 04 (`Raft Chaos`)
> **Architecture References:** `docs/BLUEPRINT.md`, `docs/REDESIGN.md`, `AGENTS.md`

---

## 1. Problem & Success Criteria

Public visitors on `/lab` need an interactive, deterministic 5-node Raft consensus laboratory that proves distributed fault tolerance, leader election, quorum log replication, split-brain safety, and reproducible chaos engineering in real time without compromising editorial latency or bounded VPS memory.

Observable success criteria:
1. Visitors can unlock and use the `04 Raft Chaos` tab on `/lab` to observe a live 5-node in-memory Raft cluster (`Follower`, `Candidate`, `Leader`) with per-node term, role, commit index, replicated log entries, and in-flight virtual network RPC packets (`RequestVote`, `AppendEntries` / heartbeats).
2. Visitors can trigger interactive chaos and consensus controls—**Kill / Restart Node** (including one-click **Kill Leader**), **Partition 3-vs-2 / Heal Network**, **Inject Virtual Delay**, **Inject Packet Drop Rate**, **Propose Client Command**, and **Reset Cluster with Seed**—and directly observe re-election, minority-partition stall, uncommitted minority entry rollback upon heal, and majority log convergence.
3. Visitors can run a **Deterministic Seed Replay** by specifying a 64-bit seed paired with either a named chaos scenario preset or a tick-stamped fault schedule, executing cleanly from tick `0` in an isolated simulation instance to reproduce identical elections, message trajectories, log state, and state digest every time.
4. Initial load on tab `04` (including zero-script crawlers and pre-connection renders) renders a real pre-populated deterministic cluster snapshot with zero placeholder dashes, and `/lab` deep links targeting tab `04` open the module directly.
5. Raft simulation runs on a dedicated lightweight worker lane inside the workload runtime—independent of the 5-second CPU benchmark queue—auto-pauses when zero `/lab` WebSocket clients are connected (`0%` idle CPU), never leaks telemetry onto editorial routes, and preserves the `< 80 MiB` idle resident-memory target.

---

## 2. Explicit Non-Goals

- **No log compaction or snapshots in v1:** Snapshot streaming and log truncation are excluded; bounded log capacity with explicit reset carries the demonstration cleanly.
- **No dynamic cluster membership changes:** Cluster topology is fixed at `5` nodes (`Node 1` through `Node 5`); adding or removing voting members is out of scope.
- **No Pre-Vote extension or explicit leadership transfer in v1:** Standard Raft randomized election timeouts, term bumping, and quorum voting carry the core invariants.
- **No on-disk Raft persistence:** Cluster logs and terms are purely in-memory volatile simulation state (disk durability and checksummed framing are already demonstrated in Module `03`).
- **No telemetry leakage onto editorial routes and no new unapproved third-party dependencies.**

---

## 3. Actors & Trust Model

- **Public Web Visitors (Untrusted):** Anonymous internet visitors who observe the shared live cluster, submit chaos actions or client command proposals, reset the shared cluster with a seed, and trigger private deterministic seed replays. Every node ID, seed, delay, drop percentage, command payload, preset name, and fault schedule entry is treated as hostile input and strictly validated before touching the simulation worker.
- **Concurrent Spectators:** Up to `200` global WebSocket viewers (`5` per IP) automatically receive live shared-cluster state snapshots at `10 Hz` while at least one `/lab` viewer is connected, whereas deterministic seed replay results return strictly to the requesting viewer to prevent cross-user disruption.
- **Dedicated Serialized Consensus Worker:** A single-writer deterministic simulation worker isolated on the workload runtime—separate from the 5-second CPU benchmark slot—advances virtual time and applies validated chaos/proposal actions without lock contention or per-node operating-system threads.

---

## 4. Core Invariants & Hard Bounds

1. **Raft Consensus Safety Invariants (Must Hold Across Every Tick & Fault Schedule):**
   - **Election Safety:** At most `1` leader may exist for any given term across all `5` nodes.
   - **Log Matching:** If two nodes contain an entry with the same index and term, their logs are identical through that index.
   - **Leader Completeness & Commit Monotonicity:** No committed entry is ever overwritten or lost; a node's commit index never decreases within a run; only a majority quorum (`>= 3` of `5` nodes) may advance the commit index.
2. **Bit-Exact Determinism:** Given the same 64-bit seed and identical tick-stamped fault/proposal sequence, two runs must produce identical node states, log contents, event traces, and state digest regardless of host CPU speed or wall-clock load.
3. **Zero Idle CPU & Non-Destructive Private Replay:** Live cluster ticking pauses automatically when `0` `/lab` WebSocket clients are connected; isolated deterministic replays execute in a fresh ephemeral instance and never mutate the shared live cluster.
4. **Printable-ASCII & Bounded Input Safety:** Client command payloads accept only trimmed non-empty printable ASCII bytes validated prior to queuing.
5. **Simulation, Memory & Rate Bounds:**
   - Fixed cluster size: `5` nodes (`1..=5`), quorum threshold `3`
   - Virtual clock step: `10 ms` per deterministic tick
   - Election timeout range: `150..=300 ms` virtual (seeded per election cycle)
   - Leader heartbeat interval: `50 ms` virtual
   - Live broadcast cadence (when `>= 1` viewer connected): `100 ms` (`10 Hz`, aligned with Runtime HUD)
   - Maximum log entries per node: `64` entries
   - Client command payload length: `1..=32` printable ASCII bytes
   - Maximum in-flight virtual network packets: `256` packets
   - Maximum recent RPC/fault events in live snapshots: `48` events
   - Injected virtual network delay range: `0..=1,000 ms`
   - Injected virtual packet drop rate range: `0..=50%`
   - Isolated deterministic replay horizon: `100..=10,000 ms` virtual (`10..=1,000` ticks)
   - Maximum scheduled fault actions per isolated replay: `16` actions
   - Maximum keyframe/trace events returned per isolated replay: `64` events
   - Dedicated consensus worker queue depth: `32` pending requests
   - Per-IP live chaos/propose cooldown: `1` action per `500 ms`
   - Per-IP shared cluster reset cooldown: `1` reset per `2,000 ms`
   - Per-IP isolated replay cooldown: `1` replay per `1,000 ms`
   - Process idle resident memory ceiling preserved: `< 80 MiB`
   - Client WebSocket frame cap preserved: `16,384` bytes; server frame cap preserved: `65,536` bytes
   - Zero new third-party dependencies in backend or frontend manifests

---

## 5. Failure & Edge-Case Policy

- **Malformed, Out-of-Range, or Non-Printable-ASCII Input:** Reject immediately at the ingress boundary with a structured protocol error before enqueuing or allocating simulation buffers.
- **Consensus Worker Queue Saturated (`32` Pending) or Per-IP Cooldown Active:** Reject immediately with explicit rejection code and retry guidance without blocking other viewers or editorial routes.
- **In-Memory Log Reaches `64` Entries:** Reject further client command proposals with a structured `log_full` outcome prompting a cluster reset, preserving existing deterministic log history rather than silently overwriting or wiping it.
- **Client Proposal Without a Leader vs. Minority-Partition Leader:** If no node currently holds `Leader` role, reject immediately with a structured `no_leader` response. If a partitioned 2-node minority still has an active `Leader`, accept the proposal into that leader's uncommitted log so spectators observe it fail to commit and subsequently roll back when the network heals under the majority leader.
- **Quorum Lost (`>= 3` Nodes Dead) or Prolonged Partition:** Keep the cluster faithfully stalled with zero synthetic leader fabrication, surfacing a clear quorum-lost status and one-click Heal / Restart All / Reset controls.
- **In-Flight Virtual Packet Queue Saturated (`256` Packets):** Drop overflow packets deterministically and increment the observable dropped-packet telemetry counter without allocating unbounded memory.
- **Invalid URL Deep-Link Parameters:** Fall back safely to default tab `04` state without client errors.

---

## 6. Open Risks / Deferred Decisions

- **Custom Arbitrary Multi-Group Partitions (Beyond 3-vs-2 & Individual Node Kill):** Supporting arbitrary user-drawn graph cuts beyond symmetric 3-vs-2 splits and per-node crash/restart is `DEFERRED` to keep the UI scannable and fault invariants clear.
- **Interactive Live Pause / Single-Step Debugger on Shared Cluster:** Live stepping is handled cleanly via isolated Deterministic Seed Replay so one viewer pausing the clock does not freeze the shared spectator feed; shared-cluster pause is `DEFERRED`.

---

## 7. Settled Trade-Off Decisions

| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| **Multiplayer & Replay Isolation** | Single shared live 5-node cluster (`O(1)` memory) plus private isolated deterministic seed replays | Per-connection live Raft clusters; shared-only cluster with no private replay | Concurrent visitors share chaos mutations on the live board, in exchange for constant memory across `200` viewers and interference-free deterministic replays. |
| **Simulation Clock Model** | Deterministic discrete `10 ms` virtual-time ticks auto-paused at `0` viewers | Real OS wall-clock async timers per node; continuous ticking when idle | Live pacing steps in discrete virtual intervals rather than sub-millisecond wall-clock jitter, buying bit-exact seed reproducibility and `0%` idle VPS CPU. |
| **Execution Concurrency** | Dedicated lightweight serialized consensus worker lane independent of the `5 s` CPU benchmark queue | Sharing the `1`-active-job CPU benchmark FIFO queue; pausing Raft whenever Load Arena runs | Adds negligible microsecond wakeups at `10 Hz` while viewers are connected, keeping `04 Raft Chaos` continuously responsive even during heavy benchmark runs. |
| **Log Capacity Policy** | Fixed `64`-entry cap per node with explicit `log_full` rejection until Reset | Log compaction / snapshots; silent ring-buffer overwrite of committed entries | Long live sessions eventually require clicking Reset to append more than `64` commands, preserving linearizable log inspection and simple bounded memory. |
| **Stalled / Broken Cluster Policy** | Stay faithfully stalled when quorum is lost until a visitor clicks Heal / Restart / Reset | Automatic background self-healing after an inactivity timer | A visitor arriving after someone killed `>= 3` nodes sees an honestly stalled cluster until they click Recover/Reset, honoring measurement honesty over hidden magic. |
