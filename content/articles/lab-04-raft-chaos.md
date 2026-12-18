---
slug: lab-04-raft-chaos
lang: en
title: "Lab 04 Guide: Raft Chaos — How 5 Servers Reach Consensus Under Crashes & Split-Brain"
summary: Understand distributed Consensus without jargon on /lab: 5-node Raft Leader election, 3-of-5 Quorum safety, 3-vs-2 Split-Brain & uncommitted Rollback, and bit-exact Deterministic Seed Replay.
tags: lab-guide, rust, consensus, raft
lab_preset_url: /lab?tab=raft
published: true
published_at: 2026-12-18T08:30:00Z
updated_at: 2026-12-18T08:30:00Z
---

> **In one sentence:** Lab 04 simulates 5 servers (`N1`..`N5`) trying to agree on one shared history (**`Raft Consensus`**)—letting you kill the leader, cut the network in two (`3 vs 2`), and watch safety hold in `0.1x` slow motion.

## 1. The 5-Person Committee Analogy

Imagine a 5-person committee where every member keeps an identical notebook of approved decisions, even if someone faints (node crash) or the room gets split by a glass wall (network partition). **`Raft`** enforces four simple rules:

1. **One `Leader` per `Term`:** The `Leader` sends steady **`Heartbeat` (`HB`)** messages. If a **`Follower`** stops hearing heartbeats, it becomes a **`Candidate`**, bumps the **`Term`** number, and sends **`RequestVote` (`RV`)** packets.
2. **Majority `Quorum` (`3 of 5`):** Winning an election or committing a log entry (**`AppendEntries` / `AE`**) requires at least **3 matching nodes**.
3. **`3 vs 2` `Split-Brain` Protection:** If the network splits so the old leader is trapped in the **2-node minority**, any command sent there stays amber (**`Uncommitted`**) because 2 nodes cannot form a quorum. Meanwhile, the **3-node majority** elects a new higher-term leader and commits entries in green (**`Committed`**).
4. **Automatic `Rollback` on Heal:** When the partition heals, the old leader sees the higher term, steps down, **rolls back** its uncommitted amber entries, and converges byte-for-byte with the majority.

## 2. Four Hands-On Chaos Experiments on `/lab`

1. **Failover (`Kill Leader`):** Click **`Kill Leader`** on **04 Raft Chaos** and watch the election timers fill up, `RV` packets fly across the canvas, and a new leader take over automatically.
2. **Split-Brain & Rollback (`Split Network (3 vs 2)`):**
   - Click **`Split Network (3 vs 2)`**.
   - Select the isolated old leader in **TARGET LEADER** and propose **`minor:stale`** -> watch it stay **amber (`Uncommitted`)** in the **Replicated Log Matrix**.
   - Switch **TARGET LEADER** back to **`Auto (Highest-Term Leader)`** and propose **`set x=42`** -> watch the 3-node majority commit it in **green (`Committed`)**.
   - Click **`Heal Network`** -> watch `minor:stale` **roll back** and all 5 nodes converge!
3. **Quorum Loss Honesty:** Kill 3 individual nodes so only 2 remain alive. The cluster honestly reports **`NO QUORUM`** and refuses new writes until you click **`Restart All Nodes`**.
4. **Bit-Exact Time Travel (`Deterministic Seed Replay`):** In the private **Deterministic Seed Replay** panel, pick **`3-vs-2 Split-Brain & Rollback`** (or **`Replay Current Live Fault History`**) and run it twice with the same **`64-Bit Seed`**—every run produces the exact same **`FNV-1a Digest`** with **`Safety: VERIFIED`** without disturbing other viewers.

## 3. Zero Idle CPU

The shared 5-node cluster runs on its own lightweight async lane on `rt-workload` and **auto-pauses completely (`0%` CPU)** whenever `0` visitors are viewing `/lab`.
