---
name: spec-implement
description: >
  Use AFTER a slice spec is LOCKED to implement an agent-delegated module or
  feature slice strictly from the spec, respecting AGENTS.md ownership
  boundaries and running repository quality gates before completion. Do NOT
  use when requirements are fuzzy (run req-analyzer) or no locked spec exists
  (run jit-spec), and NEVER use to modify src/ inside human-crafted paths.
---

# Fail-Closed Spec Implementer

Implement a single `LOCKED` slice cleanly, modularly, and verifiably—without
freelancing undocumented behavior, bloating files into monoliths, or skipping
quality gates.

## Inputs to Read First

1. `AGENTS.md` (if present) — resolve `Stacks`, `Specs Directory`,
   `Quality Gate Command`, and `Ownership & Write Boundaries`.
2. Target `LOCKED` spec in `Specs Directory` (and linked Requirements Brief
   for settled trade-offs / accepted costs).
3. Existing shared contracts/schemas referenced by the spec.
4. `references/<stack>.md` inside this skill folder for every applicable stack.

## Hard Constraints

- **Hard ownership boundary.** Check `AGENTS.md` before editing any file.
  NEVER create or edit implementation files (`src/`) in paths marked
  `human-crafted`. If asked to do so, halt and remind the user of the boundary.
- **Fail-closed on ambiguity.** If a required behavior, bound, or error case
  is missing or contradictory in the spec, STOP and ask rather than inventing
  silent defaults.
- **Zero unapproved dependencies.** Never add packages/crates to manifest files
  unless explicitly approved in the spec.
- **No monolithic dumps.** Follow the spec's module/file map. Keep files
  focused by responsibility (soft cap ~300–400 LOC per module; split cleanly
  when distinct concerns emerge).
- **Never weaken gates.** Never silence warnings with blanket `allow(...)`,
  disable lints, or delete/soften failing tests to force a green build.
- **Anti-rationalization.** Never claim "tests should pass" without executing
  them. Never leave `TODO`, `todo!()`, or stubbed error branches in delivered
  paths.

## Workflow

### Phase 1: Preflight & Implementation Plan
Before writing code:
1. Confirm the spec status is `LOCKED` and target paths are `agent-delegated`
   (or explicitly authorized test/harness paths).
2. Break the slice into small vertical sub-steps (e.g., types/contracts ->
   core module -> wiring -> acceptance tests covering every Failure Matrix row).
3. Flag any spec gap or conflict immediately before touching files.

### Phase 2: Incremental Implementation
Execute one sub-step at a time:
1. Implement public contracts and constant bounds first.
2. Implement each module per the file map, enforcing `references/<stack>.md`.
3. Write deterministic unit tests and property/edge-case tests mapping directly
   to every numbered Acceptance Oracle in the spec.
4. Run targeted checks after each sub-step rather than waiting until the end.

### Phase 3: Mandatory Quality Gates & Handoff
1. Run the exact `Quality Gate Command` from `AGENTS.md` (format, lint,
   typecheck, full relevant test suite).
2. Fix every failure or warning without weakening checks.
3. Report concisely:
   - **Files created/modified** (grouped by role)
   - **Oracle coverage** (mapping spec oracle IDs -> test names)
   - **Gate results** (exact commands run and observed pass/fail output)
   - **Explicit deviations or blockers** (must be `None` unless approved)

End by stating the slice is ready for `redteam-review`.