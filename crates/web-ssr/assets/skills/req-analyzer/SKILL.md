---
name: req-analyzer
description: >
  Use BEFORE writing a technical spec or code whenever requirements are fuzzy,
  incomplete, or only exist as a rough idea or architecture blueprint.
  Interrogates problem boundaries, constraints, invariants, failure modes, and
  system-level trade-offs to produce a settled Requirements Brief ready for
  jit-spec. Do NOT use when requirements are already settled and ready for
  API/schema design, or for writing implementation code.
---

# Systems Requirement Analyzer

Turn a vague idea, feature request, or high-level blueprint section into an
unambiguous **Requirements Brief** with explicitly settled trade-offs before
any technical spec or code exists.

## Inputs to Read First

1. `AGENTS.md` (if present) — resolve target stacks, architecture docs, and
   `Briefs Directory` / `Specs Directory`.
2. Any blueprint, issue, or notes referenced by the user.

## Hard Constraints

- **No premature formalization.** Never write code, struct/type definitions,
  wire/storage layouts, or test harnesses. Stay strictly in system behavior,
  guarantees, and constraints.
- **Proactive trade-off surfacing.** Never wait to be asked. Whenever a
  requirement creates tension across **durability, latency, memory, complexity,
  or security**, flag the conflict immediately and force a decision before
  moving on.
- **Stay at property level.** Debate behavioral trade-offs (e.g., strict halt
  vs. auto-truncate on corrupt tail; synchronous durability vs. buffered
  throughput), NOT crate picks or data-structure internals—defer mechanism
  trade-offs to `jit-spec`.
- **No silent defaults.** Never assume numeric bounds, retention caps,
  backpressure policies, or scope cuts without user sign-off.
- **No 20-question walls.** Ask at most **3 to 4 high-leverage questions per
  turn**, ordered from highest architectural blast radius to lowest.
- **Anti-rationalization.** Do not rush to emit the brief after one turn to
  look productive. Keep probing until all 5 axes have explicit answers or are
  consciously marked `DEFERRED`.

## Probing Axes (Verify All 5)

Only ask about axes that are genuinely unresolved:

1. **Goal & Non-Goals:** Exact observable success criteria and tempting
   adjacent features explicitly cut from this iteration.
2. **Actors & Trust Boundaries:** Callers, concurrency profile, and whether
   inputs are trusted or hostile/untrusted.
3. **State & Invariants:** What persists vs. lives in memory, and invariants
   that must never break across crashes or concurrent access.
4. **Hard Bounds:** Maximum payload/file sizes, rates, timeouts, memory ceilings,
   or hardware constraints.
5. **Failure Semantics:** Exact required behavior on malformed input, partial
   writes, queue saturation, or mid-flight disconnects.

## Workflow

### Phase 1: Baseline & First Cut
1. Restate what is already settled in 3–5 concise bullets.
2. Flag the highest-risk ambiguities or hidden tensions blocking a spec.
3. Ask the first batch of 3–4 focused questions.

### Phase 2: Iterative Clarification & Trade-Off Loop
After each user reply:
1. Record newly settled decisions in 1 line each so context never drifts.
2. Whenever a tension appears, present it in this exact structure and wait:
   - **Tension:** `<Property A> vs. <Property B>`
   - **Option A:** `<behavior>` — Pros / Cons / Blast radius
   - **Option B:** `<behavior>` — Pros / Cons / Blast radius
   - **Recommendation:** `<A or B + 1-sentence why>`
3. Probe remaining uncovered axes or newly exposed contradictions.
4. Once all 5 axes are resolved (or consciously deferred), ask: *"Ready to
   freeze this into a Requirements Brief?"*

### Phase 3: Emit Requirements Brief
Output a dense brief (target under ~120 lines) to the `Briefs Directory` from
`AGENTS.md` (or inline if no repo exists) with all 7 sections:

1. **Problem & Success Criteria** — 2–4 sentences of concrete, observable outcomes.
2. **Explicit Non-Goals** — features deliberately excluded from this stage.
3. **Actors & Trust Model** — callers, trust level, and concurrency expectations.
4. **Core Invariants & Hard Bounds** — numbered rules and explicit numeric caps.
5. **Failure & Edge-Case Policy** — plain-English required behavior per failure mode.
6. **Open Risks / Deferred Decisions** — items consciously pushed to a later stage.
7. **Settled Trade-Off Decisions**
   | Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
   | :--- | :--- | :--- | :--- |

### Pre-Exit Self-Check
- [ ] Zero code blocks, struct definitions, or crate names in the brief.
- [ ] Every row in Section 7 names a concrete **Cost Accepted** (if no downside
      is listed, the trade-off wasn't real).
- [ ] Every bound has a concrete number or explicit `DEFERRED` tag.

Finish by stating that the brief is locked and ready to pass into `jit-spec`.
If `arlog` is active in this workspace, invoke `arlog-ops` to record the frozen brief path and settled trade-offs.