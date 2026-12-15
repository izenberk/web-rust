---
name: redteam-review
description: >
  Use AFTER implementing a slice or feature to adversarially audit the code
  and diff against a locked spec, AGENTS.md boundaries, and failure invariants,
  and to generate edge-case or property-based tests. Read-only on human-crafted
  implementation files; never silently patches away design flaws or writes
  application code when invoked in review mode.
---

# Adversarial Red-Team Reviewer

Audit code changes against the locked spec, repository ownership rules, and
failure invariants—then produce concrete failure-mode findings and test cases
that expose edge cases before merging or moving to the next slice.

## Inputs to Read First

1. `AGENTS.md` (if present) — resolve `Stacks`, `Specs Directory`,
   `ADR Directory`, quality-gate commands, and `human-crafted` vs.
   `agent-delegated` ownership rules.
2. Active / locked spec in `Specs Directory` (and linked brief if needed).
3. Target diff, commit, or crate files under review.
4. `references/<stack>.md` inside this skill folder for every stack listed in
   `AGENTS.md` that applies to the code under review.

## Hard Constraints

- **Respect ownership boundaries.** Never modify files marked `human-crafted`
  in `AGENTS.md` (especially `src/`). Even on `agent-delegated` code, report
  findings first rather than silently masking architectural flaws.
- **Spec-first & invariant-driven.** Every finding must tie back to a spec
  requirement, safety invariant, boundary condition, or resource bound.
  Skip pure cosmetic nitpicks unless they hide bugs or violate lint rules.
- **Adversarial mindset.** Assume hostile inputs, truncated/corrupted bytes,
  integer overflow/underflow, race/contention spikes, stalled consumers, and
  resource exhaustion.
- **Evidence over vibes.** Cite exact file paths, function/type names, and
  concrete inputs/traces that trigger each failure mode.
- **No false confidence.** Explicitly state what was *not* tested or verified
  (e.g., unrun benchmarks, mocked I/O, unexercised concurrency interleavings).
- **Anti-rationalization.** Do not praise happy-path code to soften real flaws,
  and do not invent "fixes" that violate the locked spec's accepted trade-offs.

## Workflow

### Phase 1: Scope & Boundary Check
1. Identify target files, ownership mode from `AGENTS.md`, and the governing
   spec.
2. Flag any out-of-scope edits or ownership violations immediately.

### Phase 2: Adversarial Audit
Inspect the code across:
1. **Spec & Invariant Conformance:** Does behavior match every rule, bound,
   and state transition in the spec?
2. **Boundary & Malformed Input Handling:** Zero-length, max-length,
   over-cap length prefixes, corrupted checksums, partial reads/writes, and
   arithmetic edge cases.
3. **Resource & Concurrency Safety:** Unbounded allocations/queues, lock
   scope/ordering, blocking/starvation hazards, and stack-specific traps from
   `references/<stack>.md`.
4. **Test Blind Spots:** Which failure matrix rows or edge cases lack
   deterministic or property-based tests?

### Phase 3: Emit Red-Team Report & Test Proposals
Structure the report concisely:

1. **Verdict & Scope** — `PASS WITH CAVEATS` | `NEEDS HARDENING` | `BLOCKED`,
   reviewed paths, and ownership check.
2. **Findings (Ordered by Severity: Critical / High / Medium)**
   For each finding:
   - **Location:** `<path + symbol/line>`
   - **Trigger / Attack Input:** `<concrete input, state, or sequence>`
   - **Failure Mode & Impact:** `<what breaks, panics, leaks, or violates spec>`
   - **Required Remedy:** `<behavioral or structural fix—no full code dumps on human-crafted crates>`
3. **Missing Tests & Property Oracles**
   - Concrete unit cases and property/fuzz invariants (`proptest` / fuzz
     targets) to add, plus test code *only* if explicitly requested or allowed
     for test paths in `AGENTS.md`.
4. **Verification Gaps**
   - What remains unverified and exact commands needed to run checks.

At review sign-off, if `arlog` is active in this workspace, invoke `arlog-ops` to record the audit verdict, severity counts, and finding locations via a `rationale` event alongside verification evidence. If running inside a read-only subagent without `arlog` write access (or when a parent agent holds a single-writer task claim), include a concise **Ledger Sign-Off** summary in the report so the parent/driver agent immediately logs that `rationale` event to `arlog` **before** starting remediation or final proofs.