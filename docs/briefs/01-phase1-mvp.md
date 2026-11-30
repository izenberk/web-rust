# Requirements Brief: Phase 1 MVP — Mission Control Portfolio & Load Arena

- **Status:** `LOCKED`
- **Source Architecture:** [BLUEPRINT.md](../BLUEPRINT.md)

## 1. Problem & Success Criteria
Build a public, interactive Mission Control web portfolio that demonstrates live systems telemetry, strict runtime isolation, and tail-latency benchmarking under real load on a compact Linux VPS. Phase 1 succeeds when: (1) any visitor can open the single-page Mission Control UI and understand the engineer's profile within 2 minutes via the Fast-Track Overview tab; (2) the always-on Runtime HUD streams live process heap usage, allocation rates, uptime, active workload tasks, and Linux resident memory every 100 ms without stalling while heavy Load Arena benchmarks run; (3) anonymous visitors can run single-mode Contention and Serialization benchmarks through a fair multiplayer queue, spectate active runs live, and compare p50/p95/p99/p99.9 tail-latency results side-by-side in the UI; and (4) the process returns heap usage cleanly after runs finish without crashing or leaking unbounded memory under hostile traffic.

## 2. Explicit Non-Goals
- Phase 2 labs: Mechanical Sympathy Lab (False Sharing, AoS vs. SoA) and Custom Binary WAL / Hex Guestbook.
- Phase 3 lab: 5-Node In-Memory Raft Consensus & Chaos Simulator.
- User accounts, login flows, roles, or administrative control panels.
- Persistent disk storage or databases (all Phase 1 runtime state is 100% ephemeral in memory).
- External network load generation against third-party URLs or visitor endpoints.
- Automated multi-mode back-to-back A/B batches inside a single queued job (each job runs one selected benchmark mode; side-by-side comparison happens in the UI).

## 3. Actors & Trust Model
- **Actors:** 100% anonymous, unauthenticated public internet visitors (recruiters, engineers, curious users, and potentially hostile bots/scrapers) connecting through a browser.
- **Trust Boundary:** All client inputs, message sizes, parameters, and traffic rates are treated as untrusted and potentially adversarial. The service sits behind a reverse proxy; client IP identity for rate limiting and connection caps is derived from the trusted proxy forwarding header, falling back safely to peer socket address outside the trusted proxy boundary.
- **Concurrency Profile:** Up to 200 concurrent connected viewers spectating live telemetry and active runs simultaneously, sharing a single active heavy workload slot.

## 4. Core Invariants & Hard Bounds
1. **Control-Plane Priority Invariant:** Control-plane responsiveness (UI serving, 100 ms HUD ticks, live trace, queue updates) takes priority over raw workload saturation on 1–2 core hosts; workload loops must cooperatively yield and respect core headroom.
2. **Single Active Heavy Job:** At most `1` Load Arena job executes globally at any instant so concurrent runs cannot distort latency measurements.
3. **Per-Client Queue Fairness:** At most `1` active or queued job per client/IP at any instant.
4. **Pre-Allocated Fixed Workload Memory:** All workload test buffers are pre-allocated at startup within a fixed ceiling; user parameters never trigger unbounded heap allocation.
5. **Monotonic Tail Latencies:** Reported latency percentiles must always satisfy `p50 <= p95 <= p99 <= p99.9 <= max`.
6. **Hard Numeric Bounds:**
   - Target VPS Envelope: `1–2` CPU cores, `4 GB` RAM, up to `50 GB` SSD
   - Container cgroup CPU / RAM cap: `DEFERRED` (set during Phase 1 deployment packaging)
   - Telemetry HUD broadcast cadence: `100 ms`
   - Max concurrent connected viewers: `200`
   - Max concurrent connections per IP: `5`
   - Max global waiting queue depth: `32`
   - Per-IP job submission rate limit: `1` job per `5 seconds`
   - Hard maximum execution duration per heavy run: `5,000 ms` (`5 seconds`)
   - Fixed pre-allocated workload arena memory cap: `<= 64 MB`
   - Slow-viewer disconnect threshold: `10 seconds` of sustained lag or unresponsiveness
   - Client ingress message cap: `16,384 bytes` (`16 KiB`)

## 5. Failure & Edge-Case Policy
- **Queue Saturation:** When `32` jobs are already waiting, immediately reject new submissions with explicit rejection feedback; never evict existing queued jobs.
- **Per-Client Limit / Rate Limit Violation:** Reject excess submissions immediately with a clear reason and retry guidance when rate-limited.
- **Requester Disconnects While Queued:** Cancel and remove their pending job before it reaches the active execution slot.
- **Requester Disconnects Mid-Run:** Allow the already-running job to finish normally for remaining spectators (still capped at `5 seconds`).
- **5-Second Hard Timeout Reached:** Stop workload execution cooperatively and publish the partial statistics gathered up to the cutoff, explicitly flagged as timeout-clamped.
- **Slow or Unresponsive Viewer:** Drop stale telemetry/progress frames (latest-wins) so lagging viewers remain pinned to real-time; if sustained lag or unresponsiveness persists for `10 seconds`, terminate that viewer's connection cleanly without affecting other viewers.
- **Malformed, Oversized, or Out-of-Bounds Input:** Reject fail-closed prior to allocating unbounded memory or admitting work to the queue; never panic or crash the process.
- **Non-Linux Host Environment:** When Linux process memory counters are unavailable (e.g., local macOS/Windows development), report OS resident memory as unavailable (`N/A`) while keeping live process heap telemetry operational.

## 6. Open Risks / Deferred Decisions
- **Deployment Container Resource Limits:** Exact container memory and CPU quota values (`DEFERRED` to Phase 1 deployment spec).
- **Reverse Proxy Header Hardening:** Exact trusted proxy CIDR/allowlist configuration (`DEFERRED` to Server Control spec).
- **1-Core Contention Fidelity:** On a 1-vCPU instance, multi-worker lock contention reflects OS time-slicing rather than true simultaneous multi-core cache contention; accepted as an inherent hardware floor.
- **Phase 2 & Phase 3 Persistence / Storage Rotation:** All disk WAL quotas, corruption recovery, and Raft simulation bounds (`DEFERRED` to Phase 2/3 briefs).

## 7. Settled Trade-Off Decisions
| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| Brief & MVP Scope | Phase 1 MVP only | Whole-system Phases 1–3 brief upfront | Phase 2/3 requirements require separate briefs and additive schema updates later |
| 1–2 Core Scheduling Priority | Protect Control-Plane headroom first | Saturate all cores freely for max throughput | Lower peak benchmark throughput and softer multi-core contention on 1-core hosts |
| Queue Saturation Policy | Reject immediately when full (cap 32) | Evict oldest queued job | Burst visitors face immediate rejection during traffic spikes |
| Disconnect Handling | Cancel if queued; finish active run for spectators | Abort active runs immediately; or run disconnected queued jobs | Up to 5 s of compute can continue after requester leaves if run already started |
| 5-Second Timeout Output | Return partial stats marked timeout-clamped | Discard timed-out run as hard error | Partial runs have shorter sample windows than requested duration |
| Slow-Viewer Backpressure | Drop stale frames (latest-wins), disconnect after 10 s sustained lag | Buffer all frames; or disconnect on first dropped frame | Slow clients miss intermediate ticks before hitting the 10 s cutoff |
| Load Arena Run Granularity | Single benchmark mode per queued run (UI side-by-side compare) | Automated back-to-back A/B bundle inside one 5 s slot | Visitors must submit two separate runs to compare modes A and B |
| OS Telemetry Portability | Graceful `N/A` fallback for OS RSS on non-Linux hosts | Hard-fail startup outside Linux | Local non-Linux dev cannot verify OS RSS parsing without Linux/container testing |
