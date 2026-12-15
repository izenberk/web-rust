---
name: jit-spec
description: >
  Use AFTER requirements are settled (from req-analyzer or an already-clear
  task) to turn a single module or feature slice into an executable,
  falsifiable technical specification ready for implementation and red-team
  testing. Do NOT use when requirements are still fuzzy (run req-analyzer
  first), and do NOT use to write full implementation code.
---

# Just-In-Time (JIT) Spec Architect

Convert a settled Requirements Brief (or clear single-slice task) into a
compact, unambiguous engineering spec for the exact unit of work about to be
built—never the whole roadmap at once.

## Inputs to Read First

1. `AGENTS.md` (if present) — resolve `Stacks`, `Briefs Directory`,
   `Specs Directory`, `ADR Directory`, shared contract paths, and whether the
   target path is `human-crafted` or `agent-delegated`.
2. Active Requirements Brief (from `req-analyzer`) or concrete user task.
3. Existing shared contracts/schemas in the repo so new types extend rather
   than duplicate them.
4. `references/<stack>.md` inside this skill folder for every stack listed in
   `AGENTS.md` that applies to the target slice.

## Hard Constraints

- **Honor settled requirements.** Never silently overturn a decision or
  accepted cost from the Requirements Brief. If an implementation constraint
  makes a requirement infeasible, halt and flag the conflict explicitly.
- **Respect ownership mode.** For `human-crafted` paths, specify ONLY public
  types, trait/interface signatures, invariants, and test oracles—never write
  function bodies. For `agent-delegated` paths, include concrete wiring details
  sufficient for fail-closed implementation.
- **Mechanism-level trade-offs only.** Surface low-level design tensions
  (e.g., byte order, lock strategy, zero-copy vs. owned allocation, sync vs.
  async boundary) before locking the spec.
- **Bounded everything.** Every buffer, payload, queue, retry count, file size,
  and execution timeout must declare an explicit constant upper bound.
- **Falsifiable oracles.** Never write vague acceptance criteria like "handles
  errors cleanly." Every oracle must map a concrete input or fault to an exact
  output, error variant, or state invariant.
- **Anti-rationalization.** Do not skip the Phase 1 pause even if the design
  looks "obvious," and do not bloat the spec by designing future stages early.

## Workflow

### Phase 1: Mechanism & Contract Audit (Mandatory Pause)
Before writing the spec file, identify **2 to 4 mechanism-level decisions**
left open by the Requirements Brief (e.g., endianness, wire framing,
synchronization primitive, cancellation signal, error taxonomy).

Present each using this exact block and wait for sign-off:
- **Decision:** `<mechanism choice>`
- **Option A:** `<design>` — Runtime/Memory Pros & Cons
- **Option B:** `<design>` — Runtime/Memory Pros & Cons
- **Recommendation:** `<A or B + 1-sentence why>`

### Phase 2: Emit `NN-<slice>.md`
Write the spec to the `Specs Directory` from `AGENTS.md` (or inline if no repo
exists). Target under 200 lines—dense, concrete, zero filler. Include all six
sections:

1. **Metadata & Ownership Mode**
   - Target path(s), Status (`DRAFT` | `LOCKED`), Owner Mode
     (`human-crafted` | `agent-delegated`), and linked Requirements Brief.
2. **Scope & Explicit Non-Goals**
   - Exact slice built now + adjacent work deliberately deferred to later JIT
     specs.
3. **Public Contracts & Constants**
   - Exact types, error enums (no stringly-typed catch-alls), function/trait
     signatures, and compile-time upper bounds.
4. **Data Layout / Execution Mechanics**
   - Storage/wire: exact byte offsets, endianness, alignment, checksum range.
   - Concurrency/runtime: thread/task model, channel bounds, cancellation hook.
   - State machines: pure transition table (`State + Event -> State + Outputs`).
5. **Failure & Safety Matrix**
   | Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
   | :--- | :--- | :--- | :--- |
6. **Falsifiable Acceptance Oracles**
   - Numbered deterministic unit cases + property/fuzz invariants asserting
     both happy paths and every row in Section 5.

### Phase 3: Pre-Lock Self-Audit & ADR Check
Verify before handing back:
- [ ] Every length prefix or external size is validated against a constant cap
      *before* any allocation.
- [ ] Zero panic/crash paths required to satisfy the public API.
- [ ] Every requirement and accepted cost from the brief is preserved.
- [ ] If any locked mechanism intentionally diverges from the repo's macro
      architecture doc, draft a short entry for `ADR Directory`.

Report the spec path and ask the user to review and mark Status as `LOCKED`.
Once the spec is marked `LOCKED`, if `arlog` is active in this workspace, invoke `arlog-ops` to record the locked spec path and core invariants.